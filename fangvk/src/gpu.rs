// fangvk::gpu - the Vulkan renderer: an offscreen colour target (4x multisampled with a resolve, when the device can) and a depth
// target, one render pass, a sky pipeline (a screen-covering triangle) and a scenery pipeline (position, normal, colour
// vertices, lit and fogged per fragment), static meshes in GPU memory, one dynamic vertex buffer for things that change every
// frame (the skinned character), instanced drawing of posed meshes (horde_reserve, horde_set_pose, horde_draw: a persistent
// buffer with a vertex region per pose and one per-instance matrix and tint, a crowd in one draw call per pose), and a read-back of the finished image into a fang Framebuffer.
//
// Frame: begin_frame, any number of draw_mesh / draw_dynamic / hud_*, then end_frame (offscreen: waits for the GPU and fills the
// framebuffer) or end_frame_present (windowed, see Gpu::new_windowed: blits the finished image to a swapchain image and presents it;
// the GPU is waited for at the next begin_frame, not before).
//
// Everything that can fail returns an Err(String) that names the Vulkan call and its VkResult. Handles are created in a fixed
// order and stored as they are made, so dropping a Gpu (also one whose creation failed half way) destroys exactly what exists.
// Tuning from the environment: FANG_VK_VALIDATE=1 enables the Khronos validation layer (messages go to stderr and are
// counted), FANG_VK_MSAA=1|2|4|8 asks for a sample count, FANG_VK_DEVICE=n picks a physical device, FANG_VK_STAGING=1
// forces static meshes through a staging buffer even where they could be written directly, FANG_VK_BAR_MB=n (a test switch) treats
// direct mesh blocks past n MB as failed allocations, FANG_VK_HLSL=1 takes the sky from its HLSL port. The window (xcb, or Win32) is made by
// fangvk::window; this module only gets its connection and id.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use fang::camera::Camera;
use fang::color::Color;
use fang::font;
use fang::frame::Framebuffer;
use fang::math::Vec3;

use crate::clouds::{self, CloudPass};
use crate::compute::{self, Compute, Device};
use crate::marks::{self, Marks, Passes};
use crate::mesh::{corners_once, vertex_words, HordeInstance, TreeInstance, Vertex, INSTANCE_BYTES, TREE_INSTANCE_BYTES, VERTEX_BYTES};
use crate::spv;
use crate::sys::*;

mod grove; // branching trees in great number
mod puff; // soft dust, smoke and flames
mod wires; // thin wires, near and far
pub use puff::MOST_PUFFS;
pub use grove::GroveDraw;
mod look; // the richer look: shadows, materials, clouds (FANG_VK_LOOK=1)
pub use look::{DAY_FLOATS, DAY_HEAD, DAY_HEAVEN, DAY_LAMPS, DAY_MIST, DAY_ROOMS, DAY_ROOM_VECS, DAY_SNOW, DAY_STARS}; // the block of the time of day (Gpu::look_day)
mod post; // what the look does to the finished scene (ambient occlusion, glow, grade) and its overlay
pub use post::{words_pieces, words_width};
mod sprite; // pictures, texel by texel (rattlib's sprites and textured shapes)
pub use sprite::PictureVertex;

static VALIDATION_ERRORS: AtomicU32 = AtomicU32::new(0);
static VALIDATION_WARNINGS: AtomicU32 = AtomicU32::new(0);

// How many validation errors and warnings the layer has reported so far (always 0, 0 unless validation is on).
pub fn validation_counts() -> (u32, u32) {
    (VALIDATION_ERRORS.load(Ordering::SeqCst), VALIDATION_WARNINGS.load(Ordering::SeqCst))
}

const FRAMES: usize = 2; // frames in flight in native windowed mode (offscreen and wasm32 keep 1 active slot)
const FRAME_PUSH_BYTES: u32 = 128;
const SKY_PUSH_BYTES: u32 = 96;
const DYNAMIC_BYTES: usize = 8 << 20;
const DYNAMIC_MAX_BYTES: usize = 32 << 20;
const POOL_BLOCK_BYTES: u64 = 16 << 20; // a block of the mesh memory pool (a request larger than this gets a block of its own)
const POOL_RESERVE_BLOCKS: usize = 10; // a window run gets this many blocks at the start: one made during a flight costs that frame 3 to 7 ms
const POOL_ALIGN: u64 = 320; // LCM(64, 20): every mesh starts at a multiple of both 64 bytes and VERTEX_BYTES (20)
const STAGING_BYTES: usize = 16 << 20; // the persistent staging buffer that uploads to device-local blocks go through
const SCALE_LEAST: i32 = 50; // set_render_scale's: with fewer pixels to go by, post_easu.frag has nothing to find edges in
const MAX_FRAME_DIM: i32 = 8192; // the largest frame side (the largest a window-sized frame is drawn at)
const HUD_VERTEX_BYTES: usize = 12;
const HUD_MAX_VERTICES: usize = 60000;
const MODULES: usize = 10;
const FAR_PARAM_BYTES: usize = 512; // the uniform buffer of the far pass (Gpu::draw_far, 32 vec4s)
const BOUND_WORLD: u32 = 0; // the scenery pipelines, as bound_pipe says which one is bound
const BOUND_HORDE: u32 = 1;
const BOUND_BLEND: u32 = 2;
const BOUND_FAR: u32 = 3; // the far-terrain pipeline (its own layout): the next scenery draw binds its pipeline again
const SHAPE_STEP: f32 = 4194304.0; // what draw_trees adds to the ring number for the house shape, twice for the road strip (tree.vert reads floor(ring / 2^22) as the mode)
const BOUND_TREES: u32 = 4; // the distant-tree pipeline (instanced stand-ins, see draw_trees)
const BOUND_ROADS: u32 = 5; // the same for the distant road strips (slot 2), which blend (road.frag)
const BLEND_SRC_ALPHA: u32 = 6; // VkBlendFactor
const BLEND_ONE_MINUS_SRC_ALPHA: u32 = 7;
const BOUND_PLANTS: u32 = 6; // the look's plant pipeline (look.rs draw_plants); it has no twin without the look
const BOUND_GROVE: u32 = 8; // the look's branching trees (grove.rs); no twin without the look
const BOUND_PEOPLE: u32 = 7; // the look's dressed crowd (look.rs people_draw); no twin without the look either
const BOUND_PUFF: u32 = 9; // the look's dust, smoke and flames (puff.rs); no twin without the look
const BOUND_LEAVES: u32 = 10; // the leaves of those trees (grove.rs)
const BOUND_PLANTS_FAR: u32 = 11; // the plants through a scope (look.rs draw_plants_far)
const BOUND_WIRES: u32 = 12; // thin wires (wires.rs)

// What the scene looks like: the light, the fog and the sky. Colours are 8-bit, as everywhere in Fang.
#[derive(Clone, Copy)]
pub struct Environment {
    pub light_dir: Vec3, // from the surface towards the light, any length
    pub ambient: f32,
    pub fog_color: Color,
    pub fog_start: f32,
    pub fog_end: f32,
    pub sky_top: Color, // the sky fades from this at the zenith to the fog colour at the horizon
    pub sun_glow: f32,  // strength of the glow around the light in the sky (0 for none)
}

// Counters for the frame that was drawn last, and the time its steps took, in microseconds.
#[derive(Clone, Copy)]
pub struct Stats {
    pub triangles: u32, // submitted to the GPU (meshes that are outside the view are not)
    pub draws: u32,
    pub culled: u32, // meshes skipped because they are outside the view
    pub submit_us: u64,
    pub wait_us: u64, // offscreen: waiting for the frame just submitted; windowed: waiting for the previous frame (at begin_frame)
    pub readback_us: u64,
    pub acquire_us: u64, // windowed: getting the next swapchain image (this is where the display's refresh rate shows)
    pub present_us: u64, // windowed: vkQueuePresentKHR
}

// What the uploads of meshes and instance batches have done since the start (the difference of two readings is what a frame did).
#[derive(Clone, Copy)]
pub struct Work {
    pub bytes: u64,    // bytes uploaded to the mesh pool
    pub blocks: u64,   // blocks the pool got from the driver, and the time that took, microseconds
    pub block_us: u64,
    pub flush_us: u64, // staged uploads: sending the copies and waiting for them, microseconds
}

// One corner of an overlay rectangle: a position in normalized device coordinates and a colour. (Pixel positions are turned into
// these by hud_rect.)
#[repr(C)]
#[derive(Clone, Copy)]
struct HudVertex {
    x: f32,
    y: f32,
    color: [u8; 4],
}

// The window a Gpu presents to, from fangvk::window::Window: on Linux the xcb connection and window id, on Windows the module
// handle (HINSTANCE) and window handle (HWND) of the Win32 window.
#[derive(Clone, Copy)]
pub struct WindowTarget {
    pub connection: usize,
    pub window: usize,
}

// The instance extension that makes a surface from the window, and what to say when the driver lacks it.
#[cfg(not(windows))]
const SURFACE_EXTENSION: &[u8] = b"VK_KHR_xcb_surface\0";
#[cfg(windows)]
const SURFACE_EXTENSION: &[u8] = b"VK_KHR_win32_surface\0";
#[cfg(not(windows))]
const NO_SURFACE_MESSAGE: &str = "this Vulkan driver cannot present to an X window (it lacks VK_KHR_surface or VK_KHR_xcb_surface, or the validation layer is not installed)";
#[cfg(windows)]
const NO_SURFACE_MESSAGE: &str = "this Vulkan driver cannot present to a window (it lacks VK_KHR_surface or VK_KHR_win32_surface, or the validation layer is not installed)";

fn sub_u64(a: u64, b: u64) -> u64 {
    if a > b {
        a - b
    } else {
        0
    }
}

pub type MeshId = usize;
pub type TextureId = usize;

// The bytes one texel of a texture format takes (0 for a format that texture_create does not accept).
pub fn texel_bytes(format: u32) -> usize {
    if format == FORMAT_R8G8B8A8_UNORM || format == FORMAT_R32_SFLOAT {
        return 4;
    }
    if format == FORMAT_R16_UNORM {
        return 2;
    }
    0
}

// A 2D texture: an image (one mip level) in device memory that the shaders sample, with the view of it.
struct TextureSlot {
    live: bool,
    ready: bool, // has been through its first layout transition (a live texture is in SHADER_READ_ONLY_OPTIMAL between uploads)
    image: u64,
    mem: u64,
    view: u64,
    width: i32,
    height: i32,
    format: u32,
    bytes: usize,
    // texture_upload_rows: a staging buffer of the texture's size, made at the first use, filled a few rows a call from the top
    rows_buf: u64,
    rows_mem: u64,
    rows_ptr: *mut u8,
    rows_filled: i32, // rows of the buffer that hold the content being collected
    rows_due: bool,   // all of them do: the next begin_frame copies the buffer to the image
    rows_sent_mask: u8, // bit `slot`: that copy is in a frame whose fence has not been waited for
}

// One big buffer with its memory that meshes are carved out of: `free` is the list of unused ranges (offset, length), sorted by offset and
// merged where they touch. `ptr` is the whole block mapped (host visible memory) or null (device-local: uploads go through staging).
struct Block {
    buffer: u64,
    memory: u64,
    size: u64,
    ptr: *mut u8,
    free: Vec<(u64, u64)>,
}

// A copy waiting for flush_uploads: from the staging buffer to a block.
#[derive(Clone, Copy)]
struct StagedCopy {
    dst: u64,
    dst_offset: u64,
    src_offset: u64,
    size: u64,
}

// See-through glass triangles routed to P_GLASS (glass.frag) when the richer look is active:
// MAT_CARGLASS (24), or MAT_GLASS (8) with SPLINTERS grain (color.a == 2) and neither MAT_LIT nor MAT_INDOOR.
fn is_see_through_glass(v: &Vertex) -> bool {
    let raw = v.normal[3] as u8;
    let mat = raw & 31;
    let flags = raw & 96; // MAT_LIT (32) | MAT_INDOOR (64)
    mat == 24 || (mat == 8 && flags == 0 && v.color[3] == 2)
}

struct MeshSlot {
    live: bool,
    buffer: u64, // the block's buffer
    block: usize,
    offset: u64, // where the mesh starts in it
    bytes: u64, // the range it holds (aligned)
    vertices: u32, // 0 for a shape with indices: what draws plain meshes leaves it alone
    glass_vertices: u32, // see-through glass vertices stored directly after `vertices` (when look.on)
    glass_center: Vec3, // bounding-box center of those glass vertices (for back-to-front sorting)
    indices: u32, // upload_shape: the corners of its triangles ...
    index_at: u64, // ... and where in the buffer their numbers start (behind its vertices, in the same range)
    center: Vec3, // bounding sphere of the vertices as given (before the draw call's offset)
    radius: f32,
}

#[derive(Clone, Copy)]
pub struct GpuOptions {
    pub look: Option<bool>,
    pub clouds: Option<bool>,
    pub msaa: Option<u32>,
    pub ao: Option<bool>,
    pub bloom: Option<bool>,
    pub grade: Option<bool>,
    pub scale: Option<i32>, // see Gpu::set_render_scale
    pub reserve_blocks: Option<usize>,
}

impl GpuOptions {
    pub fn from_env() -> GpuOptions {
        GpuOptions { look: None, clouds: None, msaa: None, ao: None, bloom: None, grade: None, scale: None, reserve_blocks: None }
    }
}

pub struct Gpu {
    width: i32,
    height: i32,
    scene_w: i32, // what the scene is drawn at: smaller than the frame with a render scale under 100
    scene_h: i32,
    scale: i32,
    opts: GpuOptions,
    validating: bool,
    instance: VkInstance,
    messenger: u64,
    phys: VkPhysicalDevice,
    device: VkDevice,
    queue: VkQueue,
    family: u32,
    pipeline_cache: u64,
    cache_header: [u8; 28],
    look_set_bound: bool,
    mem: VkPhysicalDeviceMemoryProperties,
    max_allocations: u32,
    allocations: u32,
    samples: u32,
    depth_format: u32,
    device_name: String,
    staging: bool, // new mesh blocks are filled through the staging buffer (blocks already made keep how they are written: Block::ptr)
    bar_limit: u64, // FANG_VK_BAR_MB in bytes: no more direct mesh blocks than this
    cmd_pool: u64,
    frame_slot: usize, // 0 or 1 in native windowed mode; always 0 otherwise
    cmd: VkCommandBuffer, // active slot mirror (= cmds[frame_slot]) for post.rs / sprite.rs
    cmds: [VkCommandBuffer; FRAMES],
    xfer_cmd: [VkCommandBuffer; FRAMES],
    fence: [u64; FRAMES],
    xfer_fence: u64,
    color_image: u64,
    color_mem: u64,
    color_view: u64,
    msaa_image: u64,
    msaa_mem: u64,
    msaa_view: u64,
    depth_image: u64,
    depth_mem: u64,
    depth_view: u64,
    render_pass: u64,
    framebuffer: u64,
    readback_buf: u64,
    readback_mem: u64,
    readback_ptr: *mut u8,
    dyn_buf: u64, // active slot mirror (= dyn_bufs[frame_slot]) for post.rs / sprite.rs
    dyn_mem: u64, // active slot mirror
    dyn_ptr: *mut u8, // active slot mirror
    dyn_bufs: [u64; FRAMES],
    dyn_mems: [u64; FRAMES],
    dyn_ptrs: [*mut u8; FRAMES],
    dyn_size: [usize; FRAMES],
    dyn_target: usize,
    dyn_needed: usize,
    dyn_cursor: usize,
    modules: [u64; MODULES],
    layout: u64,
    pipe_world: u64,
    pipe_sky: u64,
    pipe_hud: u64,
    pipe_horde: u64,
    pipe_blend: u64,
    pipe_trees: u64,
    pipe_roads: u64,
    pipe_wires: u64,
    wires: Vec<(MeshId, Vec3, i32)>, // draw_wires' queue for this frame: mesh, offset, the chunk view's half-width
    tree_edge: [f32; 3],     // where the branching trees' stand-ins fade in: up to how far from the camera, over how wide a ring (trees_edge)
    tree_mesh: [usize; 3],   // the shared shapes (uploaded meshes) the stand-ins are instances of: 0 the tree, 1 the house, 2 the road strip; usize::MAX before trees_shape
    tree_vp: [f32; 16],      // the view-projection matrix of the tree pass: the scenery's with a depth row that keeps its precision at kilometres (begin_frame)
    // textures and the far pass (see texture_create, far_set, draw_far)
    height_fmt: u32,
    push_limit: u32,
    ubo_limit: u32,
    sampler: u64,
    set_layout: u64,
    far_layout: u64,
    desc_pool: u64,
    desc_set: [u64; FRAMES],
    pipe_far: u64,
    far_buf: [u64; FRAMES],
    far_mem: [u64; FRAMES],
    far_ptr: [*mut u8; FRAMES],
    far_color: usize,
    far_height: usize,
    far_lakes: usize,
    far_fine: usize,
    far_bound: bool, // far_set has been called: the descriptor sets hold the four textures, or will at their next begin_frame
    far_dirty: [bool; FRAMES], // far_set's textures are not in slot s's descriptor set yet
    far_drawn: bool, // draw_far has been called in this frame
    skip_sky: bool,  // skip sky.frag in begin_frame when far.frag will overwrite 100% of pixels
    textures: Vec<TextureSlot>,
    tex_free: Vec<usize>,
    grove: grove::GroveBuffer, // the frame's records of the branching trees
    puffs: puff::PuffBuffer,   // and of the dust, smoke and flames
    horde_buf: u64,
    horde_mem: u64,
    horde_ptr: *mut u8,
    horde_at: Vec<usize>,    // where each pose region starts in the horde buffer's pose section (per frame slot when 2 frames in flight)
    horde_room: Vec<usize>,  // and its size in bytes
    horde_pose_stride: usize, // distance between slot 0 and slot 1 pose sections (0 when 1 active frame)
    horde_inst_base: usize,  // where the instances start in the buffer
    horde_inst_cap: usize,   // how many instances fit per frame slot
    horde_inst_used: usize,  // instances written this frame
    horde_verts: Vec<u32>,   // vertices in each pose region
    horde_pose_radius: Vec<f32>, // bounding radius of each pose region
    horde_pose_gen: Vec<u64>,
    horde_pose_slot_gen: [Vec<u64>; FRAMES],
    horde_pose_cache: Vec<Vec<u8>>,
    swarm_buf: u64, // the instances of the shared meshes drawn many times over (swarm_draw), a part for each frame slot
    swarm_mem: u64,
    swarm_ptr: *mut u8,
    swarm_cap: usize,  // how many fit per frame slot
    swarm_used: usize, // written this frame
    cloud: CloudPass,        // the cloud layer (clouds.rs), off unless FANG_VK_CLOUDS=1
    bound_pipe: u32,         // which of the scenery pipelines is bound (BOUND_WORLD, BOUND_HORDE, BOUND_BLEND)
    bound_vb_block: usize,   // pool block currently bound at binding 0 offset 0 (usize::MAX if none)
    hud_verts: Vec<HudVertex>,
    pub plain_triangles: bool, // hud_triangle draws without the look too (the launcher's portrait)
    // windowed mode (all zero offscreen)
    windowed: bool,
    vsync: bool,
    follow_window: bool, // the frame is the swapchain's size: the render targets are made again when the window changes size
    target: WindowTarget,
    surface: u64,
    swapchain: u64,
    sc_images: Vec<u64>,
    sc_format: u32,
    sc_extent: VkExtent2D,
    present_mode: u32,
    present_fallback: bool,
    blit_linear: bool,
    acquire_sem: [u64; FRAMES],
    render_sems: Vec<u64>,
    marks: Marks,
    submitted: [bool; FRAMES], // slot s is on the queue and fence[s] not yet waited for
    rebuild: bool,   // the swapchain no longer fits the window (or does not exist yet)
    minimized: bool, // the window has no area: nothing to present to
    recreations: u32,
    frame_resizes: u32,
    meshes: Vec<MeshSlot>,
    free_slots: Vec<usize>,
    pending_free: [Vec<(usize, u64, u64)>; FRAMES], // ranges released while slot s may draw them: (block, offset, bytes)
    blocks: Vec<Block>,
    pool_used: u64,
    staging_buf: [u64; 2],
    staging_mem: [u64; 2],
    staging_ptr: [*mut u8; 2],
    staging_size: [usize; 2],
    staging_in_flight: [bool; 2],
    staging_slot_for_frame: [Option<usize>; FRAMES],
    staging_cur: usize,
    staging_used: usize,
    copies: Vec<StagedCopy>,
    in_frame: bool,
    frame_pc: [f32; 32],
    planes: [[f32; 4]; 6],
    square: f32, // of the picture's height: the side of the square in its middle that is all one sees of it, 0: one sees the whole (seen_square)
    dynamic_overflow: bool,
    look: look::Look,
    post: post::Post,
    sprites: sprite::Sprites,
    pub stats: Stats,
    pub work: Work,
    pub compute: Compute, // compute passes, storage buffers and the draws that read them (compute.rs)
}

fn vk(what: &str, r: i32) -> Result<(), String> {
    if r == SUCCESS {
        return Ok(());
    }
    Err(format!("{} failed: {} ({})", what, result_name(r), r))
}

// A NUL-terminated C string as a String.
fn c_string(p: *const u8) -> String {
    let mut s = String::new();
    if p.is_null() {
        return s;
    }
    let mut i = 0usize;
    while i < 8192 {
        // SAFETY: the loader hands us NUL-terminated strings; the scan stops at the NUL (or after 8 KiB)
        let b = unsafe { *p.add(i) };
        if b == 0 {
            break;
        }
        s.push(b as char);
        i += 1;
    }
    s
}

extern "C" fn debug_callback(severity: u32, _kinds: u32, data: *const VkDebugUtilsMessengerCallbackDataEXT, _user: *mut u8) -> u32 {
    let mut message = String::new();
    let mut id = String::new();
    if !data.is_null() {
        // SAFETY: the validation layer passes a valid callback-data struct whose strings live for the call
        let d = unsafe { *data };
        message = c_string(d.p_message);
        id = c_string(d.p_message_id_name);
    }
    let kind = if severity >= DEBUG_UTILS_MESSAGE_SEVERITY_ERROR_BIT_EXT {
        VALIDATION_ERRORS.fetch_add(1, Ordering::SeqCst);
        "error"
    } else {
        VALIDATION_WARNINGS.fetch_add(1, Ordering::SeqCst);
        "warning"
    };
    eprintln!("fangvk: validation {}: [{}] {}", kind, id, message);
    0
}

type CreateMessengerFn = extern "C" fn(VkInstance, *const VkDebugUtilsMessengerCreateInfoEXT, *const u8, *mut u64) -> i32;
type DestroyMessengerFn = extern "C" fn(VkInstance, u64, *const u8);

fn null<T>() -> *const T {
    std::ptr::null()
}

fn extent3(w: i32, h: i32) -> VkExtent3D {
    VkExtent3D { width: w as u32, height: h as u32, depth: 1 }
}

impl Gpu {
    // Creates the renderer for frames of width x height pixels.
    pub fn new(width: i32, height: i32) -> Result<Gpu, String> {
        Gpu::new_with(width, height, GpuOptions::from_env())
    }

    pub fn new_with(width: i32, height: i32, opts: GpuOptions) -> Result<Gpu, String> {
        if width < 1 || height < 1 || width > 8192 || height > 8192 {
            return Err(format!("unsupported frame size {}x{}", width, height));
        }
        let mut g = Gpu::blank(width, height);
        g.opts = opts;
        // on an error `g` is dropped here and releases what had been made
        g.init()?;
        Ok(g)
    }

    // Creates a renderer that presents to a window (made by fangvk::window::Window, which has to outlive the Gpu). With `follow` false,
    // frames of width x height pixels are drawn offscreen as before and scaled to the window by a blit (the aspect ratio is kept,
    // the rest is black). With `follow` true, width x height is only the first size: the frame is the size of the swapchain (the
    // window), and the render targets are made again whenever it changes (see `sync_window`); the blit then copies 1:1. A frame
    // larger than 8192 pixels either way is drawn at 8192 and scaled. `vsync` false asks for an immediate or mailbox present mode,
    // which falls back to FIFO where there is none.
    pub fn new_windowed(width: i32, height: i32, target: &WindowTarget, vsync: bool, follow: bool) -> Result<Gpu, String> {
        Gpu::new_windowed_with(width, height, target, vsync, follow, GpuOptions::from_env())
    }

    pub fn new_windowed_with(width: i32, height: i32, target: &WindowTarget, vsync: bool, follow: bool, opts: GpuOptions) -> Result<Gpu, String> {
        if width < 1 || height < 1 || width > 8192 || height > 8192 {
            return Err(format!("unsupported frame size {}x{}", width, height));
        }
        let mut g = Gpu::blank(width, height);
        g.windowed = true;
        g.cloud.windowed = true;
        g.vsync = vsync;
        g.follow_window = follow;
        g.target = *target;
        g.opts = opts;
        // on an error `g` is dropped here and releases what had been made
        g.init()?;
        Ok(g)
    }

    fn blank(width: i32, height: i32) -> Gpu {
        Gpu {
            width: width,
            height: height,
            scene_w: width,
            scene_h: height,
            scale: 100,
            opts: GpuOptions::from_env(),
            validating: false,
            instance: 0,
            messenger: 0,
            phys: 0,
            device: 0,
            queue: 0,
            family: 0,
            pipeline_cache: 0,
            cache_header: [0u8; 28],
            look_set_bound: false,
            mem: VkPhysicalDeviceMemoryProperties {
                memory_type_count: 0,
                memory_types: [VkMemoryType { property_flags: 0, heap_index: 0 }; 32],
                memory_heap_count: 0,
                memory_heaps: [VkMemoryHeap { size: 0, flags: 0 }; 16],
            },
            max_allocations: 4096,
            allocations: 0,
            samples: 1,
            depth_format: FORMAT_D32_SFLOAT,
            device_name: String::new(),
            staging: false,
            bar_limit: u64::MAX,
            cmd_pool: 0,
            frame_slot: 0,
            cmd: 0,
            cmds: [0usize; FRAMES],
            xfer_cmd: [0usize; FRAMES],
            fence: [0; FRAMES],
            xfer_fence: 0,
            color_image: 0,
            color_mem: 0,
            color_view: 0,
            msaa_image: 0,
            msaa_mem: 0,
            msaa_view: 0,
            depth_image: 0,
            depth_mem: 0,
            depth_view: 0,
            render_pass: 0,
            framebuffer: 0,
            readback_buf: 0,
            readback_mem: 0,
            readback_ptr: std::ptr::null_mut(),
            dyn_buf: 0,
            dyn_mem: 0,
            dyn_ptr: std::ptr::null_mut(),
            dyn_bufs: [0; FRAMES],
            dyn_mems: [0; FRAMES],
            dyn_ptrs: [std::ptr::null_mut(); FRAMES],
            dyn_size: [0; FRAMES],
            dyn_target: DYNAMIC_BYTES,
            dyn_needed: 0,
            dyn_cursor: 0,
            modules: [0u64; MODULES],
            layout: 0,
            pipe_world: 0,
            pipe_sky: 0,
            pipe_hud: 0,
            pipe_horde: 0,
            pipe_blend: 0,
            pipe_trees: 0,
            pipe_roads: 0,
            pipe_wires: 0,
            wires: Vec::new(),
            tree_edge: [0.0; 3],
            tree_mesh: [usize::MAX; 3],
            tree_vp: [0.0f32; 16],
            height_fmt: FORMAT_R8G8B8A8_UNORM,
            push_limit: 0,
            ubo_limit: 0,
            sampler: 0,
            set_layout: 0,
            far_layout: 0,
            desc_pool: 0,
            desc_set: [0; FRAMES],
            pipe_far: 0,
            far_buf: [0; FRAMES],
            far_mem: [0; FRAMES],
            far_ptr: [std::ptr::null_mut(); FRAMES],
            far_color: 0,
            far_height: 0,
            far_lakes: 0,
            far_fine: 0,
            far_bound: false,
            far_dirty: [false; FRAMES],
            far_drawn: false,
            skip_sky: false,
            textures: Vec::new(),
            tex_free: Vec::new(),
            grove: grove::GroveBuffer::off(),
            puffs: puff::PuffBuffer::off(),
            horde_buf: 0,
            horde_mem: 0,
            horde_ptr: std::ptr::null_mut(),
            horde_at: Vec::new(),
            horde_room: Vec::new(),
            horde_pose_stride: 0,
            horde_inst_base: 0,
            horde_inst_cap: 0,
            horde_inst_used: 0,
            horde_verts: Vec::new(),
            horde_pose_radius: Vec::new(),
            horde_pose_gen: Vec::new(),
            horde_pose_slot_gen: [Vec::new(), Vec::new()],
            horde_pose_cache: Vec::new(),
            swarm_buf: 0,
            swarm_mem: 0,
            swarm_ptr: std::ptr::null_mut(),
            swarm_cap: 0,
            swarm_used: 0,
            bound_pipe: BOUND_WORLD,
            bound_vb_block: usize::MAX,
            hud_verts: Vec::new(),
            plain_triangles: false,
            windowed: false,
            vsync: true,
            follow_window: false,
            target: WindowTarget { connection: 0, window: 0 },
            surface: 0,
            swapchain: 0,
            sc_images: Vec::new(),
            sc_format: 0,
            sc_extent: VkExtent2D { width: 0, height: 0 },
            present_mode: PRESENT_MODE_FIFO_KHR,
            present_fallback: false,
            blit_linear: false,
            acquire_sem: [0; FRAMES],
            render_sems: Vec::new(),
            marks: Marks::off(),
            submitted: [false; FRAMES],
            rebuild: false,
            minimized: false,
            recreations: 0,
            frame_resizes: 0,
            meshes: Vec::new(),
            free_slots: Vec::new(),
            pending_free: [Vec::new(), Vec::new()],
            blocks: Vec::new(),
            pool_used: 0,
            staging_buf: [0u64; 2],
            staging_mem: [0u64; 2],
            staging_ptr: [std::ptr::null_mut(); 2],
            staging_size: [0usize; 2],
            staging_in_flight: [false; 2],
            staging_slot_for_frame: [None; FRAMES],
            staging_cur: 0,
            staging_used: 0,
            copies: Vec::new(),
            in_frame: false,
            frame_pc: [0.0f32; 32],
            cloud: CloudPass::off(),
            planes: [[0.0f32; 4]; 6],
            square: 0.0,
            dynamic_overflow: false,
            look: look::Look::off(),
            post: post::Post::off(),
            sprites: sprite::Sprites::off(),
            work: Work { bytes: 0, blocks: 0, block_us: 0, flush_us: 0 },
            stats: Stats { triangles: 0, draws: 0, culled: 0, submit_us: 0, wait_us: 0, readback_us: 0, acquire_us: 0, present_us: 0 },
            compute: Compute::new(),
        }
    }

    fn init(&mut self) -> Result<(), String> {
        self.create_instance()?;
        if self.windowed {
            self.create_surface()?;
        }
        self.pick_device()?;
        self.create_device()?;
        self.create_pipeline_cache();
        self.create_commands()?;
        self.create_targets()?;
        self.create_render_pass()?;
        self.create_framebuffer()?;
        self.create_pipelines()?;
        self.create_dynamic_buffer()?;
        self.create_far()?;
        let look = match self.opts.look {
            Some(v) => v,
            None => match std::env::var("FANG_VK_LOOK") {
                Ok(v) => v == "1",
                Err(_) => false,
            },
        };
        if look {
            self.create_post()?;
            self.create_look()?;
        }
        self.create_clouds()?;
        self.compute.attach(Device { device: self.device, phys: self.phys, family: self.family, memory: self.mem, render_pass: if self.post.on { self.post.scene_pass } else { self.render_pass }, layout: self.layout, samples: self.samples, push_limit: self.push_limit, pipeline_cache: self.pipeline_cache });
        if self.windowed {
            self.create_sync()?;
            self.create_swapchain()?;
        }
        eprintln!(
            "fangvk: {} ({}), {}x{}, {}x MSAA{}{}",
            self.device_name,
            if self.validating { "validation on" } else { "no validation" },
            self.width,
            self.height,
            self.samples,
            if self.staging { ", staged uploads" } else { "" },
            if self.windowed { format!(", window {}x{}, present mode {}", self.sc_extent.width, self.sc_extent.height, self.present_mode_name()) } else { String::new() }
        );
        if self.windowed {
            let reserve = match self.opts.reserve_blocks {
                Some(n) => n,
                None => {
                    if cfg!(target_arch = "wasm32") {
                        1
                    } else {
                        POOL_RESERVE_BLOCKS
                    }
                }
            };
            while self.blocks.len() < reserve {
                self.new_block(POOL_BLOCK_BYTES)?;
            }
        }
        Ok(())
    }

    fn active_frames(&self) -> usize {
        if self.windowed && !cfg!(target_arch = "wasm32") {
            FRAMES
        } else {
            1
        }
    }

    fn sync_slot_mirrors(&mut self) {
        let s = self.frame_slot;
        self.cmd = self.cmds[s];
        self.dyn_buf = self.dyn_bufs[s];
        self.dyn_mem = self.dyn_mems[s];
        self.dyn_ptr = self.dyn_ptrs[s];
    }

    // Skips the full-screen sky.frag pass in begin_frame() when the caller knows far.frag (COMPARE_OP_ALWAYS) will overwrite 100% of pixels.
    pub fn skip_sky(&mut self, skip: bool) {
        self.skip_sky = skip;
    }

    // From the next frame on one sees only a square in the middle of the picture, `side` times as high as that, for the caller covers the rest (the black
    // round a scope): nothing is drawn that lies wholly outside, and none of the far ground there. 0: one sees all of it.
    pub fn seen_square(&mut self, side: f32) {
        self.square = side;
    }

    // What one sees of the picture (seen_square), in pixels.
    fn seen_area(&self) -> VkRect2D {
        let (w, h) = (self.scene_w, self.scene_h);
        let half = if self.square > 0.0 { ((h as f32) * self.square * 0.5) as i32 + 1 } else { w.max(h) };
        let (x, y) = ((w / 2 - half).max(0), (h / 2 - half).max(0));
        VkRect2D { offset: VkOffset2D { x: x, y: y }, extent: VkExtent2D { width: (w - 2 * x) as u32, height: (h - 2 * y) as u32 } }
    }

    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    pub fn samples(&self) -> u32 {
        self.samples
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn is_windowed(&self) -> bool {
        self.windowed
    }

    pub fn vsync(&self) -> bool {
        self.vsync
    }

    pub fn set_vsync(&mut self, vsync: bool) {
        if self.vsync != vsync {
            self.vsync = vsync;
            self.rebuild = true;
        }
    }

    pub fn follow_window(&self) -> bool {
        self.follow_window
    }

    pub fn set_follow_window(&mut self, follow: bool) {
        self.follow_window = follow;
    }

    pub fn set_frame_size(&mut self, width: i32, height: i32) -> Result<(), String> {
        let w = width.max(64).min(MAX_FRAME_DIM);
        let h = height.max(64).min(MAX_FRAME_DIM);
        if self.width != w || self.height != h {
            self.resize_frame(w, h)?;
        }
        Ok(())
    }

    // The scene is drawn at so many hundredths of the frame's width and height (SCALE_LEAST to 100) and brought up to its size (post.rs): the frame's cost goes
    // by its pixels. What is laid over it (hud_...) stays as fine as the frame. Without the richer look the scene is always drawn whole.
    pub fn set_render_scale(&mut self, percent: i32) -> Result<(), String> {
        let k = percent.max(SCALE_LEAST).min(100);
        if self.scale != k {
            self.scale = k;
            if self.post.scales {
                self.resize_frame(self.width, self.height)?;
            }
        }
        Ok(())
    }

    // The size the scene is drawn at.
    pub fn scene_size(&self) -> (i32, i32) {
        (self.scene_w, self.scene_h)
    }

    fn scaled(&self) -> bool {
        self.scene_w != self.width || self.scene_h != self.height
    }

    // Maps a window client pixel position into frame pixel coordinates, matching record_blit's aspect-fit rectangle.
    pub fn window_to_frame(&self, wx: i32, wy: i32) -> (i32, i32) {
        let sw = self.sc_extent.width as i64;
        let sh = self.sc_extent.height as i64;
        if sw <= 0 || sh <= 0 {
            return (wx, wy);
        }
        let fw = self.width as i64;
        let fh = self.height as i64;
        let (mut dw, mut dh) = if sw * fh <= sh * fw { (sw, (fh * sw + fw / 2) / fw) } else { ((fw * sh + fh / 2) / fh, sh) };
        dw = dw.max(1).min(sw);
        dh = dh.max(1).min(sh);
        let dx = (sw - dw) / 2;
        let dy = (sh - dh) / 2;
        let fx = (((wx as i64) - dx) * fw / dw).max(0).min(fw - 1);
        let fy = (((wy as i64) - dy) * fh / dh).max(0).min(fh - 1);
        (fx as i32, fy as i32)
    }

    // The swapchain's present mode: "FIFO", "IMMEDIATE" or "MAILBOX" (with " (fallback)" when FIFO is not what was asked for).
    pub fn present_mode_name(&self) -> String {
        let n = match self.present_mode {
            PRESENT_MODE_IMMEDIATE_KHR => "IMMEDIATE",
            PRESENT_MODE_MAILBOX_KHR => "MAILBOX",
            PRESENT_MODE_FIFO_KHR => "FIFO",
            PRESENT_MODE_FIFO_RELAXED_KHR => "FIFO_RELAXED",
            _ => "unknown",
        };
        if self.present_fallback {
            return format!("{} (fallback: the one asked for is not offered)", n);
        }
        n.to_string()
    }

    // How many times the swapchain was rebuilt (a window resize, or a present that said it was out of date).
    pub fn swapchain_recreations(&self) -> u32 {
        self.recreations
    }

    // The swapchain's size in pixels (0 x 0 while the window has no area).
    pub fn swapchain_size(&self) -> (i32, i32) {
        (self.sc_extent.width as i32, self.sc_extent.height as i32)
    }

    // Tells the renderer the window is now width x height: if that is not what the swapchain has, it is rebuilt at the next frame.
    pub fn note_window_size(&mut self, width: i32, height: i32) {
        if width != self.sc_extent.width as i32 || height != self.sc_extent.height as i32 {
            self.rebuild = true;
        }
    }

    // For a renderer made with `follow`: makes the swapchain again if the window changed, then the render targets if they are not the
    // swapchain's size (a window with no area keeps the old ones). Call it at a frame boundary, before anything that reads `width()`
    // and `height()` for the coming frame (begin_frame calls it too, so a caller that does not care need not). True if the frame's
    // size changed.
    pub fn sync_window(&mut self) -> Result<bool, String> {
        if !self.windowed || !self.follow_window || self.in_frame {
            return Ok(false);
        }
        let mut waited = false;
        if self.rebuild {
            self.settle()?;
            self.create_swapchain()?;
            waited = !self.minimized;
        }
        if self.minimized {
            return Ok(false);
        }
        let w = (self.sc_extent.width as i32).min(MAX_FRAME_DIM);
        let h = (self.sc_extent.height as i32).min(MAX_FRAME_DIM);
        if w < 1 || h < 1 || (w == self.width && h == self.height) {
            return Ok(false);
        }
        self.resize_frame_inner(w, h, !waited)?;
        Ok(true)
    }

    // Makes the colour, depth and resolve images, the framebuffer and the readback buffer again at a new size. The queue is waited for
    // first. The pipelines keep their viewport (it is dynamic state), so nothing else depends on the size.
    fn resize_frame(&mut self, width: i32, height: i32) -> Result<(), String> {
        self.resize_frame_inner(width, height, true)
    }

    fn resize_frame_inner(&mut self, width: i32, height: i32, wait_idle: bool) -> Result<(), String> {
        if self.in_frame {
            return Err("the frame size cannot change inside a frame".to_string());
        }
        if wait_idle {
            // SAFETY: valid device
            unsafe { vkDeviceWaitIdle(self.device) };
            self.settle()?;
        }
        self.destroy_frame_targets();
        self.width = width;
        self.height = height;
        self.create_frame_images()?;
        self.create_framebuffer()?;
        self.frame_resizes += 1;
        Ok(())
    }

    // How many times the frame (the render targets) was made again at a new size.
    pub fn frame_resizes(&self) -> u32 {
        self.frame_resizes
    }

    // ---- instance and device ---------------------------------------------------------------------------------------

    fn create_instance(&mut self) -> Result<(), String> {
        self.validating = match std::env::var("FANG_VK_VALIDATE") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        let app = VkApplicationInfo {
            s_type: STRUCTURE_TYPE_APPLICATION_INFO,
            p_next: null(),
            p_application_name: b"fang\0".as_ptr(),
            application_version: 1,
            p_engine_name: b"fangvk\0".as_ptr(),
            engine_version: 1,
            api_version: API_VERSION_1_0,
        };
        let layers: [*const u8; 1] = [b"VK_LAYER_KHRONOS_validation\0".as_ptr()];
        let n = if self.validating { 1 } else { 0 };
        let mut exts: Vec<*const u8> = Vec::new();
        if self.validating {
            exts.push(b"VK_EXT_debug_utils\0".as_ptr());
        }
        if self.windowed {
            exts.push(b"VK_KHR_surface\0".as_ptr());
            exts.push(SURFACE_EXTENSION.as_ptr());
        }
        let info = VkInstanceCreateInfo {
            s_type: STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            p_application_info: &app,
            enabled_layer_count: n,
            pp_enabled_layer_names: layers.as_ptr(),
            enabled_extension_count: exts.len() as u32,
            pp_enabled_extension_names: exts.as_ptr(),
        };
        let mut inst: VkInstance = 0;
        // SAFETY: `info` and everything it points to outlive the call; `inst` is a valid out pointer
        let r = unsafe { vkCreateInstance(&info, null(), &mut inst) };
        if r == ERROR_EXTENSION_NOT_PRESENT && self.windowed {
            return Err(NO_SURFACE_MESSAGE.to_string());
        }
        vk("vkCreateInstance", r)?;
        self.instance = inst;
        if self.validating {
            self.create_messenger()?;
        }
        Ok(())
    }

    #[cfg(windows)]
    fn create_surface(&mut self) -> Result<(), String> {
        let info = crate::win32::VkWin32SurfaceCreateInfoKHR { s_type: crate::win32::STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR, p_next: null(), flags: 0, hinstance: self.target.connection, hwnd: self.target.window };
        let mut surf: u64 = 0;
        // SAFETY: valid instance; the module and window handles come from a live fangvk::window::Window
        let r = unsafe { crate::win32::vkCreateWin32SurfaceKHR(self.instance, &info, null(), &mut surf) };
        vk("vkCreateWin32SurfaceKHR", r)?;
        self.surface = surf;
        Ok(())
    }

    #[cfg(not(windows))]
    fn create_surface(&mut self) -> Result<(), String> {
        let info = VkXcbSurfaceCreateInfoKHR { s_type: STRUCTURE_TYPE_XCB_SURFACE_CREATE_INFO_KHR, p_next: null(), flags: 0, connection: self.target.connection, window: self.target.window as u32 };
        let mut surf: u64 = 0;
        // SAFETY: valid instance; the connection and window come from a live fangvk::window::Window
        let r = unsafe { vkCreateXcbSurfaceKHR(self.instance, &info, null(), &mut surf) };
        vk("vkCreateXcbSurfaceKHR", r)?;
        self.surface = surf;
        Ok(())
    }

    fn create_messenger(&mut self) -> Result<(), String> {
        // SAFETY: the name is NUL-terminated and the instance is valid
        let addr = unsafe { vkGetInstanceProcAddr(self.instance, b"vkCreateDebugUtilsMessengerEXT\0".as_ptr()) };
        if addr == 0 {
            return Err("the validation layer does not provide vkCreateDebugUtilsMessengerEXT".to_string());
        }
        // SAFETY: a function the loader returned for that name has exactly this signature
        let create: CreateMessengerFn = unsafe { std::mem::transmute::<usize, CreateMessengerFn>(addr) };
        let info = VkDebugUtilsMessengerCreateInfoEXT {
            s_type: STRUCTURE_TYPE_DEBUG_UTILS_MESSENGER_CREATE_INFO_EXT,
            p_next: null(),
            flags: 0,
            message_severity: DEBUG_UTILS_MESSAGE_SEVERITY_WARNING_BIT_EXT | DEBUG_UTILS_MESSAGE_SEVERITY_ERROR_BIT_EXT,
            message_type: DEBUG_UTILS_MESSAGE_TYPE_GENERAL_BIT_EXT | DEBUG_UTILS_MESSAGE_TYPE_VALIDATION_BIT_EXT | DEBUG_UTILS_MESSAGE_TYPE_PERFORMANCE_BIT_EXT,
            pfn_user_callback: debug_callback,
            p_user_data: std::ptr::null_mut(),
        };
        let mut m: u64 = 0;
        let r = create(self.instance, &info, null(), &mut m);
        vk("vkCreateDebugUtilsMessengerEXT", r)?;
        self.messenger = m;
        Ok(())
    }

    fn pick_device(&mut self) -> Result<(), String> {
        let mut count: u32 = 0;
        // SAFETY: valid instance; a null device array asks only for the count
        let r = unsafe { vkEnumeratePhysicalDevices(self.instance, &mut count, std::ptr::null_mut()) };
        vk("vkEnumeratePhysicalDevices", r)?;
        if count == 0 {
            return Err("no Vulkan device found (is a driver installed?)".to_string());
        }
        let mut devices: Vec<VkPhysicalDevice> = vec![0usize; count as usize];
        // SAFETY: `devices` has room for `count` handles
        let r = unsafe { vkEnumeratePhysicalDevices(self.instance, &mut count, devices.as_mut_ptr()) };
        if r != SUCCESS && r != INCOMPLETE {
            vk("vkEnumeratePhysicalDevices", r)?;
        }
        let forced: i32 = match std::env::var("FANG_VK_DEVICE") {
            Ok(v) => v.parse::<i32>().unwrap_or(-1),
            Err(_) => -1,
        };
        let mut best: i32 = -1;
        let mut best_score: i32 = -1;
        let mut best_family: u32 = 0;
        for i in 0..(count as usize) {
            let props = self.properties(devices[i]);
            let fam = match self.graphics_family(devices[i]) {
                Some(f) => f,
                None => continue,
            };
            let score = match props.device_type {
                PHYSICAL_DEVICE_TYPE_DISCRETE_GPU => 4,
                PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU => 3,
                PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU => 2,
                PHYSICAL_DEVICE_TYPE_CPU => 1,
                _ => 0,
            };
            if forced >= 0 {
                if forced as usize == i {
                    best = i as i32;
                    best_family = fam;
                    break;
                }
                continue;
            }
            if score > best_score {
                best_score = score;
                best = i as i32;
                best_family = fam;
            }
        }
        if best < 0 {
            if self.windowed {
                return Err("no Vulkan device has a graphics queue that can present to the window".to_string());
            }
            return Err("no Vulkan device with a graphics queue found".to_string());
        }
        let phys = devices[best as usize];
        let props = self.properties(phys);
        let mut name = String::new();
        for k in 0..256 {
            if props.device_name[k] == 0 {
                break;
            }
            name.push(props.device_name[k] as char);
        }
        self.device_name = name;
        self.max_allocations = props.limits.max_memory_allocation_count;
        self.push_limit = props.limits.max_push_constants_size;
        self.ubo_limit = props.limits.max_uniform_buffer_range;
        let mut hdr = [0u8; 28];
        let v = props.vendor_id.to_le_bytes();
        let d = props.device_id.to_le_bytes();
        let drv = props.driver_version.to_le_bytes();
        for k in 0..4 {
            hdr[k] = v[k];
            hdr[4 + k] = d[k];
            hdr[8 + k] = drv[k];
        }
        for k in 0..16 {
            hdr[12 + k] = props.pipeline_cache_uuid[k];
        }
        self.cache_header = hdr;
        self.phys = phys;
        self.family = best_family;
        // SAFETY: valid physical device and out pointer
        unsafe { vkGetPhysicalDeviceMemoryProperties(phys, &mut self.mem) };
        Ok(())
    }

    fn properties(&self, dev: VkPhysicalDevice) -> VkPhysicalDeviceProperties {
        let mut p = VkPhysicalDeviceProperties {
            api_version: 0,
            driver_version: 0,
            vendor_id: 0,
            device_id: 0,
            device_type: 0,
            device_name: [0u8; 256],
            pipeline_cache_uuid: [0u8; 16],
            limits: VkPhysicalDeviceLimits {
                max_image_dimension_1d: 0,
                max_image_dimension_2d: 0,
                max_image_dimension_3d: 0,
                max_image_dimension_cube: 0,
                max_image_array_layers: 0,
                max_texel_buffer_elements: 0,
                max_uniform_buffer_range: 0,
                max_storage_buffer_range: 0,
                max_push_constants_size: 0,
                max_memory_allocation_count: 0,
                rest: [0u64; 58],
            },
            sparse_properties: VkPhysicalDeviceSparseProperties {
                residency_standard_2d_block_shape: 0,
                residency_standard_2d_multisample_block_shape: 0,
                residency_standard_3d_block_shape: 0,
                residency_aligned_mip_size: 0,
                residency_non_resident_strict: 0,
            },
        };
        // SAFETY: valid physical device and out pointer
        unsafe { vkGetPhysicalDeviceProperties(dev, &mut p) };
        p
    }

    // From here on the GPU's time for the parts of a frame is measured (marks.rs), where the device can.
    pub fn time_passes(&mut self) {
        let mut n: u32 = self.family + 1;
        let zero = VkQueueFamilyProperties { queue_flags: 0, queue_count: 0, timestamp_valid_bits: 0, min_image_transfer_granularity: VkExtent3D { width: 0, height: 0, depth: 0 } };
        let mut fams: Vec<VkQueueFamilyProperties> = vec![zero; n as usize];
        // SAFETY: `fams` has room for `n` entries, and there are at least so many
        unsafe { vkGetPhysicalDeviceQueueFamilyProperties(self.phys, &mut n, fams.as_mut_ptr()) };
        let props = self.properties(self.phys);
        let at = &props.limits as *const VkPhysicalDeviceLimits as *const u8;
        // SAFETY: the offset is the header's (tools/check-vk-layout.sh) and lies inside the struct
        let period = unsafe { (at.add(LIMITS_TIMESTAMP_PERIOD_AT) as *const f32).read_unaligned() };
        self.marks.start(self.device, fams[self.family as usize].timestamp_valid_bits, period);
    }

    // What the GPU took for the last frame that is done: in between begin_frame and end_frame that is the frame before.
    // None: not measured.
    pub fn pass_times(&self) -> Option<Passes> {
        if self.marks.on() {
            Some(self.marks.last)
        } else {
            None
        }
    }

    fn graphics_family(&self, dev: VkPhysicalDevice) -> Option<u32> {
        let mut n: u32 = 0;
        // SAFETY: a null array asks only for the count
        unsafe { vkGetPhysicalDeviceQueueFamilyProperties(dev, &mut n, std::ptr::null_mut()) };
        if n == 0 {
            return None;
        }
        let zero = VkQueueFamilyProperties { queue_flags: 0, queue_count: 0, timestamp_valid_bits: 0, min_image_transfer_granularity: VkExtent3D { width: 0, height: 0, depth: 0 } };
        let mut fams: Vec<VkQueueFamilyProperties> = vec![zero; n as usize];
        // SAFETY: `fams` has room for `n` entries
        unsafe { vkGetPhysicalDeviceQueueFamilyProperties(dev, &mut n, fams.as_mut_ptr()) };
        for i in 0..(n as usize) {
            if fams[i].queue_flags & QUEUE_GRAPHICS_BIT != 0 && fams[i].queue_count > 0 {
                if self.surface != 0 {
                    // windowed: the queue has to be able to present to the surface too
                    let mut supported: u32 = 0;
                    // SAFETY: valid physical device, a family index below the count, the surface and an out pointer
                    let r = unsafe { vkGetPhysicalDeviceSurfaceSupportKHR(dev, i as u32, self.surface, &mut supported) };
                    if r != SUCCESS || supported == 0 {
                        continue;
                    }
                }
                return Some(i as u32);
            }
        }
        None
    }

    fn create_device(&mut self) -> Result<(), String> {
        let prio: [f32; 1] = [1.0];
        let qinfo = VkDeviceQueueCreateInfo { s_type: STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, p_next: null(), flags: 0, queue_family_index: self.family, queue_count: 1, p_queue_priorities: prio.as_ptr() };
        let dev_exts: [*const u8; 1] = [b"VK_KHR_swapchain\0".as_ptr()];
        let info = VkDeviceCreateInfo {
            s_type: STRUCTURE_TYPE_DEVICE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            queue_create_info_count: 1,
            p_queue_create_infos: &qinfo,
            enabled_layer_count: 0,
            pp_enabled_layer_names: null(),
            enabled_extension_count: if self.windowed { 1 } else { 0 },
            pp_enabled_extension_names: dev_exts.as_ptr(),
            p_enabled_features: null(),
        };
        let mut dev: VkDevice = 0;
        // SAFETY: `info` and what it points to outlive the call
        let r = unsafe { vkCreateDevice(self.phys, &info, null(), &mut dev) };
        if r == ERROR_EXTENSION_NOT_PRESENT && self.windowed {
            return Err(format!("{} does not support VK_KHR_swapchain", self.device_name));
        }
        vk("vkCreateDevice", r)?;
        self.device = dev;
        let mut q: VkQueue = 0;
        // SAFETY: the family has one queue and index 0 exists
        unsafe { vkGetDeviceQueue(dev, self.family, 0, &mut q) };
        self.queue = q;
        Ok(())
    }

    fn pipeline_cache_path() -> Option<std::path::PathBuf> {
        if cfg!(target_arch = "wasm32") {
            return None;
        }
        if let Ok(v) = std::env::var("FANG_VK_PIPELINE_CACHE") {
            let t = v.trim();
            if t == "0" {
                return None;
            }
            if !t.is_empty() {
                return Some(std::path::PathBuf::from(t));
            }
        }
        Some(std::env::temp_dir().join("fang_vk_pipeline_cache.bin"))
    }

    fn create_pipeline_cache(&mut self) {
        let mut loaded: Vec<u8> = Vec::new();
        if let Some(path) = Self::pipeline_cache_path() {
            if let Ok(bytes) = std::fs::read(&path) {
                if bytes.len() > 32 && bytes[0] == b'F' && bytes[1] == b'P' && bytes[2] == b'C' && bytes[3] == b'1' && &bytes[4..32] == &self.cache_header[..] {
                    loaded.extend_from_slice(&bytes[32..]);
                }
            }
        }
        let info = VkPipelineCacheCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            initial_data_size: loaded.len(),
            p_initial_data: if loaded.is_empty() { null() } else { loaded.as_ptr() },
        };
        let mut cache: u64 = 0;
        // SAFETY: valid device; `info` and `loaded` outlive the call
        let mut r = unsafe { vkCreatePipelineCache(self.device, &info, null(), &mut cache) };
        if r != SUCCESS && !loaded.is_empty() {
            let empty = VkPipelineCacheCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO, p_next: null(), flags: 0, initial_data_size: 0, p_initial_data: null() };
            cache = 0;
            // SAFETY: valid device; `empty` outlives the call
            r = unsafe { vkCreatePipelineCache(self.device, &empty, null(), &mut cache) };
        }
        if r == SUCCESS {
            self.pipeline_cache = cache;
        }
    }

    fn save_and_destroy_pipeline_cache(&mut self) {
        let cache = self.pipeline_cache;
        if cache == 0 {
            return;
        }
        if let Some(path) = Self::pipeline_cache_path() {
            let mut size: usize = 0;
            // SAFETY: valid device and cache; null data queries required byte count
            let r = unsafe { vkGetPipelineCacheData(self.device, cache, &mut size, std::ptr::null_mut()) };
            if r == SUCCESS && size > 0 {
                let mut out: Vec<u8> = vec![0u8; 32 + size];
                out[0] = b'F';
                out[1] = b'P';
                out[2] = b'C';
                out[3] = b'1';
                for k in 0..28 {
                    out[4 + k] = self.cache_header[k];
                }
                let mut got = size;
                // SAFETY: valid device and cache; `out[32..]` has `got` bytes of room
                let r2 = unsafe { vkGetPipelineCacheData(self.device, cache, &mut got, out[32..].as_mut_ptr()) };
                if r2 == SUCCESS && got > 0 {
                    out.truncate(32 + got);
                    let mut tmp = path.clone();
                    let name = match path.file_name() {
                        Some(n) => format!("{}.tmp", n.to_string_lossy()),
                        None => "fang_vk_pipeline_cache.bin.tmp".to_string(),
                    };
                    tmp.set_file_name(name);
                    if std::fs::write(&tmp, &out).is_ok() {
                        let _ = std::fs::rename(&tmp, &path);
                    }
                }
            }
        }
        // SAFETY: device is idle and `cache` was made from it
        unsafe { vkDestroyPipelineCache(self.device, cache, null()) };
        self.pipeline_cache = 0;
    }

    fn create_commands(&mut self) -> Result<(), String> {
        let pinfo = VkCommandPoolCreateInfo { s_type: STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, p_next: null(), flags: COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT, queue_family_index: self.family };
        let mut pool: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateCommandPool(self.device, &pinfo, null(), &mut pool) };
        vk("vkCreateCommandPool", r)?;
        self.cmd_pool = pool;
        let frames = self.active_frames();
        let count = (frames * 2) as u32;
        let ainfo = VkCommandBufferAllocateInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, p_next: null(), command_pool: pool, level: COMMAND_BUFFER_LEVEL_PRIMARY, command_buffer_count: count };
        let mut cmds: [VkCommandBuffer; FRAMES * 2] = [0usize; FRAMES * 2];
        // SAFETY: `cmds` has room for up to FRAMES * 2 buffers
        let r = unsafe { vkAllocateCommandBuffers(self.device, &ainfo, cmds.as_mut_ptr()) };
        vk("vkAllocateCommandBuffers", r)?;
        for s in 0..frames {
            self.cmds[s] = cmds[s * 2];
            self.xfer_cmd[s] = cmds[s * 2 + 1];
        }
        let finfo = VkFenceCreateInfo { s_type: STRUCTURE_TYPE_FENCE_CREATE_INFO, p_next: null(), flags: 0 };
        for s in 0..frames {
            let mut f: u64 = 0;
            // SAFETY: valid device and info
            let r = unsafe { vkCreateFence(self.device, &finfo, null(), &mut f) };
            vk("vkCreateFence", r)?;
            self.fence[s] = f;
        }
        let mut f2: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateFence(self.device, &finfo, null(), &mut f2) };
        vk("vkCreateFence", r)?;
        self.xfer_fence = f2;
        self.sync_slot_mirrors();
        Ok(())
    }

    // ---- memory ----------------------------------------------------------------------------------------------------

    // The index of a memory type that `bits` (from the requirements) allows and that has all of `required` and, if there is
    // one, also `preferred`.
    fn memory_type(&self, bits: u32, required: u32, preferred: u32) -> Option<u32> {
        let n = self.mem.memory_type_count as usize;
        for pass in 0..2 {
            let want = if pass == 0 { required | preferred } else { required };
            for i in 0..n.min(32) {
                if bits & (1u32 << (i as u32)) != 0 && self.mem.memory_types[i].property_flags & want == want {
                    return Some(i as u32);
                }
            }
        }
        None
    }

    // Allocates device memory for `req`; returns it with the property flags of the type that was used.
    fn allocate(&mut self, req: &VkMemoryRequirements, required: u32, preferred: u32) -> Result<(u64, u32), String> {
        let ty = match self.memory_type(req.memory_type_bits, required, preferred) {
            Some(t) => t,
            None => return Err(format!("no memory type with properties {:#x} among {:#x}", required, req.memory_type_bits)),
        };
        if self.allocations + 1 > self.max_allocations {
            return Err(format!("out of device memory allocations (the limit is {})", self.max_allocations));
        }
        let info = VkMemoryAllocateInfo { s_type: STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, p_next: null(), allocation_size: req.size, memory_type_index: ty };
        let mut m: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkAllocateMemory(self.device, &info, null(), &mut m) };
        vk("vkAllocateMemory", r)?;
        self.allocations += 1;
        Ok((m, self.mem.memory_types[ty as usize].property_flags))
    }

    fn free_memory(&mut self, m: u64) {
        if m != 0 && self.device != 0 {
            // SAFETY: `m` was allocated from this device and nothing uses it any more
            unsafe { vkFreeMemory(self.device, m, null()) };
            self.allocations -= 1;
        }
    }

    // A buffer with its own memory. Returns (buffer, memory, property flags of the memory).
    fn create_buffer(&mut self, size: u64, usage: u32, required: u32, preferred: u32) -> Result<(u64, u64, u32), String> {
        let info = VkBufferCreateInfo { s_type: STRUCTURE_TYPE_BUFFER_CREATE_INFO, p_next: null(), flags: 0, size: size, usage: usage, sharing_mode: SHARING_MODE_EXCLUSIVE, queue_family_index_count: 0, p_queue_family_indices: null() };
        let mut buf: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateBuffer(self.device, &info, null(), &mut buf) };
        vk("vkCreateBuffer", r)?;
        let mut req = VkMemoryRequirements { size: 0, alignment: 0, memory_type_bits: 0 };
        // SAFETY: the buffer was just created
        unsafe { vkGetBufferMemoryRequirements(self.device, buf, &mut req) };
        let (mem, flags) = match self.allocate(&req, required, preferred) {
            Ok(x) => x,
            Err(e) => {
                // SAFETY: the buffer is unused
                unsafe { vkDestroyBuffer(self.device, buf, null()) };
                return Err(e);
            }
        };
        // SAFETY: the memory is big enough (from the requirements) and offset 0 is aligned
        let r = unsafe { vkBindBufferMemory(self.device, buf, mem, 0) };
        if r != SUCCESS {
            // SAFETY: neither the buffer nor the memory is used
            unsafe { vkDestroyBuffer(self.device, buf, null()) };
            self.free_memory(mem);
            vk("vkBindBufferMemory", r)?;
        }
        Ok((buf, mem, flags))
    }

    fn destroy_buffer(&mut self, buf: u64, mem: u64) {
        if self.device == 0 {
            return;
        }
        if buf != 0 {
            // SAFETY: the GPU is done with the buffer (callers wait for the queue first)
            unsafe { vkDestroyBuffer(self.device, buf, null()) };
        }
        self.free_memory(mem);
    }

    fn map(&self, mem: u64) -> Result<*mut u8, String> {
        let mut p: *mut u8 = std::ptr::null_mut();
        // SAFETY: the memory is host visible and not mapped yet; `p` is a valid out pointer
        let r = unsafe { vkMapMemory(self.device, mem, 0, WHOLE_SIZE, 0, &mut p) };
        vk("vkMapMemory", r)?;
        Ok(p)
    }

    // ---- render targets --------------------------------------------------------------------------------------------

    // An image with its memory and a view of it: (image, memory, view). On error nothing is left allocated.
    fn create_image(&mut self, format: u32, samples: u32, usage: u32, aspect: u32) -> Result<(u64, u64, u64), String> {
        let (w, h) = (self.width, self.height);
        self.create_image_sized(format, samples, usage, aspect, w, h)
    }

    // Like create_image, for an image of width x height pixels.
    fn create_image_sized(&mut self, format: u32, samples: u32, usage: u32, aspect: u32, width: i32, height: i32) -> Result<(u64, u64, u64), String> {
        let info = VkImageCreateInfo {
            s_type: STRUCTURE_TYPE_IMAGE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            image_type: IMAGE_TYPE_2D,
            format: format,
            extent: extent3(width, height),
            mip_levels: 1,
            array_layers: 1,
            samples: samples,
            tiling: IMAGE_TILING_OPTIMAL,
            usage: usage,
            sharing_mode: SHARING_MODE_EXCLUSIVE,
            queue_family_index_count: 0,
            p_queue_family_indices: null(),
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
        };
        let mut image: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateImage(self.device, &info, null(), &mut image) };
        vk("vkCreateImage", r)?;
        let mut req = VkMemoryRequirements { size: 0, alignment: 0, memory_type_bits: 0 };
        // SAFETY: the image was just created
        unsafe { vkGetImageMemoryRequirements(self.device, image, &mut req) };
        let (mem, _flags) = match self.allocate(&req, 0, MEMORY_PROPERTY_DEVICE_LOCAL_BIT) {
            Ok(x) => x,
            Err(e) => {
                // SAFETY: the image is unused
                unsafe { vkDestroyImage(self.device, image, null()) };
                return Err(e);
            }
        };
        // SAFETY: the memory is big enough and offset 0 is aligned
        let r = unsafe { vkBindImageMemory(self.device, image, mem, 0) };
        if r != SUCCESS {
            // SAFETY: neither is used
            unsafe { vkDestroyImage(self.device, image, null()) };
            self.free_memory(mem);
            vk("vkBindImageMemory", r)?;
        }
        let vinfo = VkImageViewCreateInfo {
            s_type: STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
            p_next: null(),
            flags: 0,
            image: image,
            view_type: IMAGE_VIEW_TYPE_2D,
            format: format,
            components: VkComponentMapping { r: COMPONENT_SWIZZLE_IDENTITY, g: COMPONENT_SWIZZLE_IDENTITY, b: COMPONENT_SWIZZLE_IDENTITY, a: COMPONENT_SWIZZLE_IDENTITY },
            subresource_range: VkImageSubresourceRange { aspect_mask: aspect, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 },
        };
        let mut view: u64 = 0;
        // SAFETY: valid device, info and image
        let r = unsafe { vkCreateImageView(self.device, &vinfo, null(), &mut view) };
        if r != SUCCESS {
            // SAFETY: neither is used
            unsafe { vkDestroyImage(self.device, image, null()) };
            self.free_memory(mem);
            vk("vkCreateImageView", r)?;
        }
        Ok((image, mem, view))
    }

    // The sample counts the device supports for both a colour target and a depth target of these formats.
    fn supported_samples(&self, depth_format: u32) -> u32 {
        let mut c = VkImageFormatProperties { max_extent: extent3(0, 0), max_mip_levels: 0, max_array_layers: 0, sample_counts: 0, max_resource_size: 0 };
        let mut d = c;
        // SAFETY: valid physical device and out pointers
        let rc = unsafe {
            vkGetPhysicalDeviceImageFormatProperties(self.phys, FORMAT_R8G8B8A8_UNORM, IMAGE_TYPE_2D, IMAGE_TILING_OPTIMAL, IMAGE_USAGE_COLOR_ATTACHMENT_BIT | IMAGE_USAGE_TRANSFER_SRC_BIT, 0, &mut c)
        };
        // SAFETY: as above
        let rd = unsafe { vkGetPhysicalDeviceImageFormatProperties(self.phys, depth_format, IMAGE_TYPE_2D, IMAGE_TILING_OPTIMAL, IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, 0, &mut d) };
        if rc != SUCCESS || rd != SUCCESS {
            return 1;
        }
        c.sample_counts & d.sample_counts
    }

    fn create_targets(&mut self) -> Result<(), String> {
        // depth format: a 32-bit float one, which every device offers in one of these two forms
        let mut fp = VkFormatProperties { linear_tiling_features: 0, optimal_tiling_features: 0, buffer_features: 0 };
        // SAFETY: valid physical device and out pointer
        unsafe { vkGetPhysicalDeviceFormatProperties(self.phys, FORMAT_D32_SFLOAT, &mut fp) };
        self.depth_format = if fp.optimal_tiling_features & FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT != 0 { FORMAT_D32_SFLOAT } else { FORMAT_D32_SFLOAT_S8_UINT };
        // samples: as many as asked for (4 by default) and the device allows
        let want: u32 = match self.opts.msaa {
            Some(m) => m,
            None => match std::env::var("FANG_VK_MSAA") {
                Ok(v) => v.parse::<u32>().unwrap_or(4),
                Err(_) => 4,
            },
        };
        let ok = self.supported_samples(self.depth_format);
        let mut s = 1u32;
        for cand in [2u32, 4, 8] {
            if cand <= want && ok & cand != 0 {
                s = cand;
            }
        }
        self.samples = s;
        self.cloud.on = clouds::wanted_with(self.depth_format, self.opts.clouds);
        self.staging = match std::env::var("FANG_VK_STAGING") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        self.bar_limit = match std::env::var("FANG_VK_BAR_MB") {
            Ok(v) => match v.parse::<u64>() {
                Ok(n) => n.saturating_mul(1 << 20),
                Err(_) => u64::MAX,
            },
            Err(_) => u64::MAX,
        };

        self.post_prepare();
        self.scale = match self.opts.scale {
            Some(k) => k,
            None => match std::env::var("FANG_VK_SCALE") {
                Ok(v) => v.trim().parse::<i32>().unwrap_or(100),
                Err(_) => 100,
            },
        }.max(SCALE_LEAST).min(100);
        self.create_frame_images()
    }

    // The images of the frame (colour, the multisampled colour, depth) and the readback buffer, at the current width and height.
    fn create_frame_images(&mut self) -> Result<(), String> {
        let s = self.samples;
        let k = if self.post.scales { self.scale } else { 100 };
        self.scene_w = ((self.width * k + 50) / 100).max(1);
        self.scene_h = ((self.height * k + 50) / 100).max(1);
        let (sw, sh) = (self.scene_w, self.scene_h);
        let color_usage = IMAGE_USAGE_COLOR_ATTACHMENT_BIT | IMAGE_USAGE_TRANSFER_SRC_BIT;
        let (ci, cm, cv) = self.create_image(FORMAT_R8G8B8A8_UNORM, 1, color_usage, IMAGE_ASPECT_COLOR_BIT)?;
        self.color_image = ci;
        self.color_mem = cm;
        self.color_view = cv;
        if s > 1 {
            let (mi, mm, mv) = self.create_image_sized(FORMAT_R8G8B8A8_UNORM, s, IMAGE_USAGE_COLOR_ATTACHMENT_BIT, IMAGE_ASPECT_COLOR_BIT, sw, sh)?;
            self.msaa_image = mi;
            self.msaa_mem = mm;
            self.msaa_view = mv;
        }
        let aspect = if self.depth_format == FORMAT_D32_SFLOAT { IMAGE_ASPECT_DEPTH_BIT } else { IMAGE_ASPECT_DEPTH_BIT | IMAGE_ASPECT_STENCIL_BIT };
        let read_back = if self.cloud.on { IMAGE_USAGE_INPUT_ATTACHMENT_BIT } else { 0 };
        let (di, dm, dv) = self.create_image_sized(self.depth_format, s, IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT | self.post.depth_usage() | read_back, aspect, sw, sh)?;
        self.depth_image = di;
        self.depth_mem = dm;
        self.depth_view = dv;
        if self.cloud.on {
            let (w, h) = self.cloud.low_size(sw, sh);
            let low_fmt = if self.post.hdr { FORMAT_R16G16B16A16_SFLOAT } else { FORMAT_R8G8B8A8_UNORM };
            let (li, lm, lv) = self.create_image_sized(low_fmt, SAMPLE_COUNT_1_BIT, IMAGE_USAGE_COLOR_ATTACHMENT_BIT | IMAGE_USAGE_SAMPLED_BIT, IMAGE_ASPECT_COLOR_BIT, w, h)?;
            self.cloud.low_image = li;
            self.cloud.low_mem = lm;
            self.cloud.low_view = lv;
        }

        if !self.windowed {
            self.ensure_readback()?;
        }
        Ok(())
    }

    fn ensure_readback(&mut self) -> Result<(), String> {
        if self.readback_buf != 0 {
            return Ok(());
        }
        let bytes = (self.width as u64) * (self.height as u64) * 4;
        let (rb, rm, _f) = self.create_buffer(bytes, BUFFER_USAGE_TRANSFER_DST_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
        self.readback_buf = rb;
        self.readback_mem = rm;
        self.readback_ptr = self.map(rm)?;
        Ok(())
    }

    // Releases what create_frame_images and create_framebuffer made (the device is idle).
    // The half-size target of the cloud march and its framebuffer (all 0 without clouds). The GPU is idle.
    fn destroy_cloud_target(&mut self) {
        let d = self.device;
        self.cloud.drop_framebuffer(d);
        // SAFETY: the handles are 0 (a no-op) or were made from this device, which is idle
        unsafe {
            vkDestroyImageView(d, self.cloud.low_view, null());
            vkDestroyImage(d, self.cloud.low_image, null());
        }
        let m = self.cloud.low_mem;
        self.cloud.low_view = 0;
        self.cloud.low_image = 0;
        self.cloud.low_mem = 0;
        self.free_memory(m);
    }
    fn destroy_frame_targets(&mut self) {
        self.destroy_post_targets();
        let d = self.device;
        // SAFETY (each call below): the handle is either 0 (a no-op) or was created from this device, which is idle
        unsafe {
            vkDestroyFramebuffer(d, self.framebuffer, null());
            vkDestroyImageView(d, self.depth_view, null());
            vkDestroyImage(d, self.depth_image, null());
            vkDestroyImageView(d, self.msaa_view, null());
            vkDestroyImage(d, self.msaa_image, null());
            vkDestroyImageView(d, self.color_view, null());
            vkDestroyImage(d, self.color_image, null());
        }
        self.destroy_cloud_target();
        self.framebuffer = 0;
        self.depth_view = 0;
        self.depth_image = 0;
        self.msaa_view = 0;
        self.msaa_image = 0;
        self.color_view = 0;
        self.color_image = 0;
        let (dm, mm, cm) = (self.depth_mem, self.msaa_mem, self.color_mem);
        self.depth_mem = 0;
        self.msaa_mem = 0;
        self.color_mem = 0;
        self.free_memory(dm);
        self.free_memory(mm);
        self.free_memory(cm);
        let (b, m) = (self.readback_buf, self.readback_mem);
        self.readback_buf = 0;
        self.readback_mem = 0;
        self.readback_ptr = std::ptr::null_mut();
        self.destroy_buffer(b, m);
    }

    fn create_render_pass(&mut self) -> Result<(), String> {
        let s = self.samples;
        if self.cloud.on {
            self.cloud.create_low_pass(self.device, self.post.hdr)?;
            self.render_pass = self.cloud.render_pass(self.device, self.depth_format, s, false)?;
            return Ok(());
        }
        let msaa = s > 1;
        let color = VkAttachmentDescription {
            flags: 0,
            format: FORMAT_R8G8B8A8_UNORM,
            samples: s,
            load_op: ATTACHMENT_LOAD_OP_CLEAR,
            store_op: if msaa { ATTACHMENT_STORE_OP_DONT_CARE } else { ATTACHMENT_STORE_OP_STORE },
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
            final_layout: if msaa { IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL } else { IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL },
        };
        let depth = VkAttachmentDescription {
            flags: 0,
            format: self.depth_format,
            samples: s,
            load_op: ATTACHMENT_LOAD_OP_CLEAR,
            store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
            final_layout: IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        };
        let resolve = VkAttachmentDescription {
            flags: 0,
            format: FORMAT_R8G8B8A8_UNORM,
            samples: 1,
            load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            store_op: ATTACHMENT_STORE_OP_STORE,
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
            final_layout: IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
        };
        let attachments: [VkAttachmentDescription; 3] = [color, depth, resolve];
        let color_ref = VkAttachmentReference { attachment: 0, layout: IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL };
        let depth_ref = VkAttachmentReference { attachment: 1, layout: IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
        let resolve_ref = VkAttachmentReference { attachment: 2, layout: IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL };
        let subpass = VkSubpassDescription {
            flags: 0,
            pipeline_bind_point: PIPELINE_BIND_POINT_GRAPHICS,
            input_attachment_count: 0,
            p_input_attachments: null(),
            color_attachment_count: 1,
            p_color_attachments: &color_ref,
            p_resolve_attachments: if msaa { &resolve_ref } else { null() },
            p_depth_stencil_attachment: &depth_ref,
            preserve_attachment_count: 0,
            p_preserve_attachments: null(),
        };
        let attach_stages = PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT | PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT | PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT;
        let deps: [VkSubpassDependency; 2] = [
            // the copy out of last frame's image must be over before this frame writes the attachments
            VkSubpassDependency {
                src_subpass: SUBPASS_EXTERNAL,
                dst_subpass: 0,
                src_stage_mask: PIPELINE_STAGE_TRANSFER_BIT,
                dst_stage_mask: attach_stages,
                src_access_mask: ACCESS_TRANSFER_READ_BIT,
                dst_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT | ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT,
                dependency_flags: 0,
            },
            // the colour (or resolve) writes must be done before the copy reads them
            VkSubpassDependency {
                src_subpass: 0,
                dst_subpass: SUBPASS_EXTERNAL,
                src_stage_mask: PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
                dst_stage_mask: PIPELINE_STAGE_TRANSFER_BIT,
                src_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
                dst_access_mask: ACCESS_TRANSFER_READ_BIT,
                dependency_flags: 0,
            },
        ];
        // with multisampling the three attachments are the multisampled colour, depth and the resolve target; without, the
        // first is the (single-sampled) colour image itself and there are two
        let count: u32 = if msaa { 3 } else { 2 };
        let info = VkRenderPassCreateInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
            p_next: null(),
            flags: 0,
            attachment_count: count,
            p_attachments: attachments.as_ptr(),
            subpass_count: 1,
            p_subpasses: &subpass,
            dependency_count: 2,
            p_dependencies: deps.as_ptr(),
        };
        let mut rp: u64 = 0;
        // SAFETY: valid device; the info and everything it points to live until the call returns
        let r = unsafe { vkCreateRenderPass(self.device, &info, null(), &mut rp) };
        vk("vkCreateRenderPass", r)?;
        self.render_pass = rp;
        Ok(())
    }

    // The framebuffer over the frame's images (for the current size).
    fn create_framebuffer(&mut self) -> Result<(), String> {
        let msaa = self.samples > 1;
        let count: u32 = if msaa { 3 } else { 2 };
        let rp = self.render_pass;
        let views: [u64; 3] = if msaa { [self.msaa_view, self.depth_view, self.color_view] } else { [self.color_view, self.depth_view, 0] };
        let finfo = VkFramebufferCreateInfo {
            s_type: STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO,
            p_next: null(),
            flags: 0,
            render_pass: rp,
            attachment_count: count,
            p_attachments: views.as_ptr(),
            width: self.scene_w as u32, // (the colour image may be larger: nothing is drawn here then, see look_rest)
            height: self.scene_h as u32,
            layers: 1,
        };
        let mut fb: u64 = 0;
        // SAFETY: the views belong to this device and match the render pass
        let r = unsafe { vkCreateFramebuffer(self.device, &finfo, null(), &mut fb) };
        vk("vkCreateFramebuffer", r)?;
        self.framebuffer = fb;
        if self.post.on {
            self.create_post_targets()?; // (a resize: at start the post passes are made later)
        }
        if self.cloud.on {
            self.cloud.frame_targets(self.device, self.depth_view)?;
        }
        Ok(())
    }

    // ---- pipelines -------------------------------------------------------------------------------------------------

    fn shader_module(&mut self, words: &[u32]) -> Result<u64, String> {
        let info = VkShaderModuleCreateInfo { s_type: STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, p_next: null(), flags: 0, code_size: words.len() * 4, p_code: words.as_ptr() };
        let mut m: u64 = 0;
        // SAFETY: `words` is a whole SPIR-V module and outlives the call
        let r = unsafe { vkCreateShaderModule(self.device, &info, null(), &mut m) };
        vk("vkCreateShaderModule", r)?;
        Ok(m)
    }

    fn create_pipelines(&mut self) -> Result<(), String> {
        self.modules[0] = self.shader_module(&spv::WORLD_VERT)?;
        self.modules[1] = self.shader_module(&spv::WORLD_FRAG)?;
        // FANG_VK_HLSL=1: the sky from its HLSL port (the far pass shares the vertex module)
        let hlsl = match std::env::var("FANG_VK_HLSL") {
            Ok(v) => v == "1",
            Err(_) => false,
        };
        if hlsl {
            self.modules[2] = self.shader_module(&spv::SKY_HLSL_VERT)?;
            self.modules[3] = self.shader_module(&spv::SKY_HLSL_FRAG)?;
        } else {
            self.modules[2] = self.shader_module(&spv::SKY_VERT)?;
            self.modules[3] = self.shader_module(&spv::SKY_FRAG)?;
        }
        self.modules[4] = self.shader_module(&spv::HUD_VERT)?;
        self.modules[5] = self.shader_module(&spv::HUD_FRAG)?;
        self.modules[6] = self.shader_module(&spv::HORDE_VERT)?;
        self.modules[8] = self.shader_module(&spv::TREE_VERT)?;
        self.modules[9] = self.shader_module(&spv::ROAD_FRAG)?;

        let range = VkPushConstantRange { stage_flags: SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, offset: 0, size: FRAME_PUSH_BYTES };
        let linfo = VkPipelineLayoutCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            p_next: null(),
            flags: 0,
            set_layout_count: 0,
            p_set_layouts: null(),
            push_constant_range_count: 1,
            p_push_constant_ranges: &range,
        };
        let mut layout: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreatePipelineLayout(self.device, &linfo, null(), &mut layout) };
        vk("vkCreatePipelineLayout", r)?;
        self.layout = layout;

        let entry = b"main\0".as_ptr();
        let world_stages: [VkPipelineShaderStageCreateInfo; 2] = [
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_VERTEX_BIT, module: self.modules[0], p_name: entry, p_specialization_info: null() },
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_FRAGMENT_BIT, module: self.modules[1], p_name: entry, p_specialization_info: null() },
        ];
        let sky_stages: [VkPipelineShaderStageCreateInfo; 2] = [
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_VERTEX_BIT, module: self.modules[2], p_name: entry, p_specialization_info: null() },
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_FRAGMENT_BIT, module: self.modules[3], p_name: entry, p_specialization_info: null() },
        ];
        let hud_stages: [VkPipelineShaderStageCreateInfo; 2] = [
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_VERTEX_BIT, module: self.modules[4], p_name: entry, p_specialization_info: null() },
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_FRAGMENT_BIT, module: self.modules[5], p_name: entry, p_specialization_info: null() },
        ];
        // the crowd: the world pipeline's vertex shader with a per-instance matrix and tint, shaded by the same fragment shader
        let horde_stages: [VkPipelineShaderStageCreateInfo; 2] = [
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_VERTEX_BIT, module: self.modules[6], p_name: entry, p_specialization_info: null() },
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_FRAGMENT_BIT, module: self.modules[1], p_name: entry, p_specialization_info: null() },
        ];
        let horde_bindings: [VkVertexInputBindingDescription; 2] = [
            VkVertexInputBindingDescription { binding: 0, stride: VERTEX_BYTES as u32, input_rate: VERTEX_INPUT_RATE_VERTEX },
            VkVertexInputBindingDescription { binding: 1, stride: INSTANCE_BYTES as u32, input_rate: VERTEX_INPUT_RATE_INSTANCE },
        ];
        let horde_attrs: [VkVertexInputAttributeDescription; 7] = [
            VkVertexInputAttributeDescription { location: 0, binding: 0, format: FORMAT_R32G32B32_SFLOAT, offset: 0 },
            VkVertexInputAttributeDescription { location: 1, binding: 0, format: FORMAT_R8G8B8A8_SNORM, offset: 12 },
            VkVertexInputAttributeDescription { location: 2, binding: 0, format: FORMAT_R8G8B8A8_UNORM, offset: 16 },
            VkVertexInputAttributeDescription { location: 3, binding: 1, format: FORMAT_R32G32B32A32_SFLOAT, offset: 0 },
            VkVertexInputAttributeDescription { location: 4, binding: 1, format: FORMAT_R32G32B32A32_SFLOAT, offset: 16 },
            VkVertexInputAttributeDescription { location: 5, binding: 1, format: FORMAT_R32G32B32A32_SFLOAT, offset: 32 },
            VkVertexInputAttributeDescription { location: 6, binding: 1, format: FORMAT_R8G8B8A8_UNORM, offset: 48 },
        ];
        let vin_horde = VkPipelineVertexInputStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            vertex_binding_description_count: 2,
            p_vertex_binding_descriptions: horde_bindings.as_ptr(),
            vertex_attribute_description_count: 7,
            p_vertex_attribute_descriptions: horde_attrs.as_ptr(),
        };
        // the distant trees: one shape (binding 0, the scenery's vertex) instanced from a per-instance record (binding 1: four unorm16
        // for the position in its tile and the packed turn and shape, four unorm8 for the colour and the size), shaded by world.frag
        let tree_stages: [VkPipelineShaderStageCreateInfo; 2] = [
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_VERTEX_BIT, module: self.modules[8], p_name: entry, p_specialization_info: null() },
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_FRAGMENT_BIT, module: self.modules[1], p_name: entry, p_specialization_info: null() },
        ];
        // the distant road strips: the trees' vertex stage and input, their own fragment shader for the alpha
        let road_stages: [VkPipelineShaderStageCreateInfo; 2] = [
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_VERTEX_BIT, module: self.modules[8], p_name: entry, p_specialization_info: null() },
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_FRAGMENT_BIT, module: self.modules[9], p_name: entry, p_specialization_info: null() },
        ];
        let tree_bindings: [VkVertexInputBindingDescription; 2] = [
            VkVertexInputBindingDescription { binding: 0, stride: VERTEX_BYTES as u32, input_rate: VERTEX_INPUT_RATE_VERTEX },
            VkVertexInputBindingDescription { binding: 1, stride: TREE_INSTANCE_BYTES as u32, input_rate: VERTEX_INPUT_RATE_INSTANCE },
        ];
        let tree_attrs: [VkVertexInputAttributeDescription; 5] = [
            VkVertexInputAttributeDescription { location: 0, binding: 0, format: FORMAT_R32G32B32_SFLOAT, offset: 0 },
            VkVertexInputAttributeDescription { location: 1, binding: 0, format: FORMAT_R8G8B8A8_SNORM, offset: 12 },
            VkVertexInputAttributeDescription { location: 2, binding: 0, format: FORMAT_R8G8B8A8_UNORM, offset: 16 },
            VkVertexInputAttributeDescription { location: 3, binding: 1, format: FORMAT_R16G16B16A16_UNORM, offset: 0 },
            VkVertexInputAttributeDescription { location: 4, binding: 1, format: FORMAT_R8G8B8A8_UNORM, offset: 8 },
        ];
        let vin_trees = VkPipelineVertexInputStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            vertex_binding_description_count: 2,
            p_vertex_binding_descriptions: tree_bindings.as_ptr(),
            vertex_attribute_description_count: 5,
            p_vertex_attribute_descriptions: tree_attrs.as_ptr(),
        };
        let hud_binding = VkVertexInputBindingDescription { binding: 0, stride: HUD_VERTEX_BYTES as u32, input_rate: VERTEX_INPUT_RATE_VERTEX };
        let hud_attrs: [VkVertexInputAttributeDescription; 2] = [
            VkVertexInputAttributeDescription { location: 0, binding: 0, format: FORMAT_R32G32_SFLOAT, offset: 0 },
            VkVertexInputAttributeDescription { location: 1, binding: 0, format: FORMAT_R8G8B8A8_UNORM, offset: 8 },
        ];
        let vin_hud = VkPipelineVertexInputStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            vertex_binding_description_count: 1,
            p_vertex_binding_descriptions: &hud_binding,
            vertex_attribute_description_count: 2,
            p_vertex_attribute_descriptions: hud_attrs.as_ptr(),
        };
        let binding = VkVertexInputBindingDescription { binding: 0, stride: VERTEX_BYTES as u32, input_rate: VERTEX_INPUT_RATE_VERTEX };
        let attrs: [VkVertexInputAttributeDescription; 3] = [
            VkVertexInputAttributeDescription { location: 0, binding: 0, format: FORMAT_R32G32B32_SFLOAT, offset: 0 },
            VkVertexInputAttributeDescription { location: 1, binding: 0, format: FORMAT_R8G8B8A8_SNORM, offset: 12 },
            VkVertexInputAttributeDescription { location: 2, binding: 0, format: FORMAT_R8G8B8A8_UNORM, offset: 16 },
        ];
        let vin_world = VkPipelineVertexInputStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            vertex_binding_description_count: 1,
            p_vertex_binding_descriptions: &binding,
            vertex_attribute_description_count: 3,
            p_vertex_attribute_descriptions: attrs.as_ptr(),
        };
        let vin_sky = VkPipelineVertexInputStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            vertex_binding_description_count: 0,
            p_vertex_binding_descriptions: null(),
            vertex_attribute_description_count: 0,
            p_vertex_attribute_descriptions: null(),
        };
        let assembly = VkPipelineInputAssemblyStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, p_next: null(), flags: 0, topology: PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, primitive_restart_enable: FALSE };
        // viewport and scissor are dynamic state (set in begin_frame), so the frame can change size without making the pipelines again;
        // the values here are placeholders the specification wants and ignores
        let viewport = VkViewport { x: 0.0, y: 0.0, width: self.width as f32, height: self.height as f32, min_depth: 0.0, max_depth: 1.0 };
        let scissor = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: self.width as u32, height: self.height as u32 } };
        let dynamic_states: [u32; 2] = [DYNAMIC_STATE_VIEWPORT, DYNAMIC_STATE_SCISSOR];
        let dstate = VkPipelineDynamicStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, p_next: null(), flags: 0, dynamic_state_count: 2, p_dynamic_states: dynamic_states.as_ptr() };
        // the see-through pipeline also takes its blend constant (the alpha of a draw) from the command buffer
        let dynamic_states_blend: [u32; 3] = [DYNAMIC_STATE_VIEWPORT, DYNAMIC_STATE_SCISSOR, DYNAMIC_STATE_BLEND_CONSTANTS];
        let dstate_blend = VkPipelineDynamicStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, p_next: null(), flags: 0, dynamic_state_count: 3, p_dynamic_states: dynamic_states_blend.as_ptr() };
        let vstate = VkPipelineViewportStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, p_next: null(), flags: 0, viewport_count: 1, p_viewports: &viewport, scissor_count: 1, p_scissors: &scissor };
        // The shader flips y to get an upright picture, and Vulkan judges winding as seen on the screen, so fang front faces (counter-clockwise) stay counter-clockwise.
        let raster_world = VkPipelineRasterizationStateCreateInfo {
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
        let mut raster_sky = raster_world;
        raster_sky.cull_mode = CULL_MODE_NONE;
        let multisample = VkPipelineMultisampleStateCreateInfo {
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
        let keep = VkStencilOpState { fail_op: STENCIL_OP_KEEP, pass_op: STENCIL_OP_KEEP, depth_fail_op: STENCIL_OP_KEEP, compare_op: COMPARE_OP_ALWAYS, compare_mask: 0, write_mask: 0, reference: 0 };
        // reversed depth: the clear value is 0 (far) and a fragment passes when its depth is greater
        let depth_world = VkPipelineDepthStencilStateCreateInfo {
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
        let mut depth_sky = depth_world;
        depth_sky.depth_test_enable = FALSE;
        depth_sky.depth_write_enable = FALSE;
        // see-through: depth tested as the world's, but not written, so what is drawn later still shows behind it
        let mut depth_blend = depth_world;
        depth_blend.depth_write_enable = FALSE;
        let blend_att = VkPipelineColorBlendAttachmentState {
            blend_enable: FALSE,
            src_color_blend_factor: BLEND_FACTOR_ONE,
            dst_color_blend_factor: BLEND_FACTOR_ZERO,
            color_blend_op: BLEND_OP_ADD,
            src_alpha_blend_factor: BLEND_FACTOR_ONE,
            dst_alpha_blend_factor: BLEND_FACTOR_ZERO,
            alpha_blend_op: BLEND_OP_ADD,
            color_write_mask: COLOR_COMPONENT_R_BIT | COLOR_COMPONENT_G_BIT | COLOR_COMPONENT_B_BIT | COLOR_COMPONENT_A_BIT,
        };
        let blend = VkPipelineColorBlendStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            logic_op_enable: FALSE,
            logic_op: LOGIC_OP_COPY,
            attachment_count: 1,
            p_attachments: &blend_att,
            blend_constants: [0.0; 4],
        };
        // result = src * c + dst * (1 - c), with c the blend constant (set per draw)
        let mut blend_att_on = blend_att;
        blend_att_on.blend_enable = TRUE;
        blend_att_on.src_color_blend_factor = BLEND_FACTOR_CONSTANT_ALPHA;
        blend_att_on.dst_color_blend_factor = BLEND_FACTOR_ONE_MINUS_CONSTANT_ALPHA;
        let blend_on = VkPipelineColorBlendStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            logic_op_enable: FALSE,
            logic_op: LOGIC_OP_COPY,
            attachment_count: 1,
            p_attachments: &blend_att_on,
            blend_constants: [0.0; 4],
        };
        // road strips: blended over what is there by the shader's alpha, the target's alpha left alone
        let mut blend_att_road = blend_att;
        blend_att_road.blend_enable = TRUE;
        blend_att_road.src_color_blend_factor = BLEND_SRC_ALPHA;
        blend_att_road.dst_color_blend_factor = BLEND_ONE_MINUS_SRC_ALPHA;
        blend_att_road.src_alpha_blend_factor = BLEND_FACTOR_ZERO;
        blend_att_road.dst_alpha_blend_factor = BLEND_FACTOR_ONE;
        let blend_road = VkPipelineColorBlendStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            logic_op_enable: FALSE,
            logic_op: LOGIC_OP_COPY,
            attachment_count: 1,
            p_attachments: &blend_att_road,
            blend_constants: [0.0; 4],
        };
        let infos: [VkGraphicsPipelineCreateInfo; 8] = [
            VkGraphicsPipelineCreateInfo {
                s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
                p_next: null(),
                flags: 0,
                stage_count: 2,
                p_stages: sky_stages.as_ptr(),
                p_vertex_input_state: &vin_sky,
                p_input_assembly_state: &assembly,
                p_tessellation_state: null(),
                p_viewport_state: &vstate,
                p_rasterization_state: &raster_sky,
                p_multisample_state: &multisample,
                p_depth_stencil_state: &depth_sky,
                p_color_blend_state: &blend,
                p_dynamic_state: &dstate as *const VkPipelineDynamicStateCreateInfo as *const u8,
                layout: layout,
                render_pass: self.render_pass,
                subpass: 0,
                base_pipeline_handle: 0,
                base_pipeline_index: -1,
            },
            VkGraphicsPipelineCreateInfo {
                s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
                p_next: null(),
                flags: 0,
                stage_count: 2,
                p_stages: world_stages.as_ptr(),
                p_vertex_input_state: &vin_world,
                p_input_assembly_state: &assembly,
                p_tessellation_state: null(),
                p_viewport_state: &vstate,
                p_rasterization_state: &raster_world,
                p_multisample_state: &multisample,
                p_depth_stencil_state: &depth_world,
                p_color_blend_state: &blend,
                p_dynamic_state: &dstate as *const VkPipelineDynamicStateCreateInfo as *const u8,
                layout: layout,
                render_pass: self.render_pass,
                subpass: 0,
                base_pipeline_handle: 0,
                base_pipeline_index: -1,
            },
            // the overlay: flat-coloured rectangles over the finished picture, no depth, no culling
            VkGraphicsPipelineCreateInfo {
                s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
                p_next: null(),
                flags: 0,
                stage_count: 2,
                p_stages: hud_stages.as_ptr(),
                p_vertex_input_state: &vin_hud,
                p_input_assembly_state: &assembly,
                p_tessellation_state: null(),
                p_viewport_state: &vstate,
                p_rasterization_state: &raster_sky,
                p_multisample_state: &multisample,
                p_depth_stencil_state: &depth_sky,
                p_color_blend_state: &blend,
                p_dynamic_state: &dstate as *const VkPipelineDynamicStateCreateInfo as *const u8,
                layout: layout,
                render_pass: self.render_pass,
                subpass: self.cloud.overlay_subpass(),
                base_pipeline_handle: 0,
                base_pipeline_index: -1,
            },
            // instanced posed meshes: the scenery pass with a per-instance matrix and tint
            VkGraphicsPipelineCreateInfo {
                s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
                p_next: null(),
                flags: 0,
                stage_count: 2,
                p_stages: horde_stages.as_ptr(),
                p_vertex_input_state: &vin_horde,
                p_input_assembly_state: &assembly,
                p_tessellation_state: null(),
                p_viewport_state: &vstate,
                p_rasterization_state: &raster_world,
                p_multisample_state: &multisample,
                p_depth_stencil_state: &depth_world,
                p_color_blend_state: &blend,
                p_dynamic_state: &dstate as *const VkPipelineDynamicStateCreateInfo as *const u8,
                layout: layout,
                render_pass: self.render_pass,
                subpass: 0,
                base_pipeline_handle: 0,
                base_pipeline_index: -1,
            },
            // see-through scenery: the world pipeline blended over the picture by a constant, depth tested and not written
            VkGraphicsPipelineCreateInfo {
                s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
                p_next: null(),
                flags: 0,
                stage_count: 2,
                p_stages: world_stages.as_ptr(),
                p_vertex_input_state: &vin_world,
                p_input_assembly_state: &assembly,
                p_tessellation_state: null(),
                p_viewport_state: &vstate,
                p_rasterization_state: &raster_world,
                p_multisample_state: &multisample,
                p_depth_stencil_state: &depth_blend,
                p_color_blend_state: &blend_on,
                p_dynamic_state: &dstate_blend as *const VkPipelineDynamicStateCreateInfo as *const u8,
                layout: layout,
                render_pass: self.render_pass,
                subpass: self.cloud.overlay_subpass(),
                base_pipeline_handle: 0,
                base_pipeline_index: -1,
            },
            // the distant trees: the scenery pass with an instance record per tree (shaders/tree.vert)
            VkGraphicsPipelineCreateInfo {
                s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
                p_next: null(),
                flags: 0,
                stage_count: 2,
                p_stages: tree_stages.as_ptr(),
                p_vertex_input_state: &vin_trees,
                p_input_assembly_state: &assembly,
                p_tessellation_state: null(),
                p_viewport_state: &vstate,
                p_rasterization_state: &raster_world,
                p_multisample_state: &multisample,
                p_depth_stencil_state: &depth_world,
                p_color_blend_state: &blend,
                p_dynamic_state: &dstate as *const VkPipelineDynamicStateCreateInfo as *const u8,
                layout: layout,
                render_pass: self.render_pass,
                subpass: 0,
                base_pipeline_handle: 0,
                base_pipeline_index: -1,
            },
            // the distant road strips: the same, with blending (depth written, so crossing strips do not add up)
            VkGraphicsPipelineCreateInfo {
                s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
                p_next: null(),
                flags: 0,
                stage_count: 2,
                p_stages: road_stages.as_ptr(),
                p_vertex_input_state: &vin_trees,
                p_input_assembly_state: &assembly,
                p_tessellation_state: null(),
                p_viewport_state: &vstate,
                p_rasterization_state: &raster_world,
                p_multisample_state: &multisample,
                p_depth_stencil_state: &depth_world,
                p_color_blend_state: &blend_road,
                p_dynamic_state: &dstate as *const VkPipelineDynamicStateCreateInfo as *const u8,
                layout: layout,
                render_pass: self.render_pass,
                subpass: 0,
                base_pipeline_handle: 0,
                base_pipeline_index: -1,
            },
            // wires (wires.rs): the road strips' shaders and blending, but seen from both sides, depth tested and not written, over the clouds
            VkGraphicsPipelineCreateInfo {
                s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
                p_next: null(),
                flags: 0,
                stage_count: 2,
                p_stages: road_stages.as_ptr(),
                p_vertex_input_state: &vin_trees,
                p_input_assembly_state: &assembly,
                p_tessellation_state: null(),
                p_viewport_state: &vstate,
                p_rasterization_state: &raster_sky,
                p_multisample_state: &multisample,
                p_depth_stencil_state: &depth_blend,
                p_color_blend_state: &blend_road,
                p_dynamic_state: &dstate as *const VkPipelineDynamicStateCreateInfo as *const u8,
                layout: layout,
                render_pass: self.render_pass,
                subpass: self.cloud.overlay_subpass(),
                base_pipeline_handle: 0,
                base_pipeline_index: -1,
            },
        ];
        let mut pipes: [u64; 8] = [0u64; 8];
        // SAFETY: the infos and all they point to (locals above) live until the call returns; `pipes` has room for eight
        let r = unsafe { vkCreateGraphicsPipelines(self.device, self.pipeline_cache, 8, infos.as_ptr(), null(), pipes.as_mut_ptr()) };
        // a failed call may still have made some of them, so keep whatever handles there are
        self.pipe_sky = pipes[0];
        self.pipe_world = pipes[1];
        self.pipe_hud = pipes[2];
        self.pipe_horde = pipes[3];
        self.pipe_blend = pipes[4];
        self.pipe_trees = pipes[5];
        self.pipe_roads = pipes[6];
        self.pipe_wires = pipes[7];
        vk("vkCreateGraphicsPipelines", r)?;
        Ok(())
    }

    fn create_dynamic_buffer(&mut self) -> Result<(), String> {
        let frames = self.active_frames();
        let size = self.dyn_target.max(DYNAMIC_BYTES);
        for s in 0..frames {
            let (b, m, _f) = self.create_buffer(size as u64, BUFFER_USAGE_VERTEX_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
            let p = match self.map(m) {
                Ok(p) => p,
                Err(e) => {
                    self.destroy_buffer(b, m);
                    return Err(e);
                }
            };
            self.dyn_bufs[s] = b;
            self.dyn_mems[s] = m;
            self.dyn_ptrs[s] = p;
            self.dyn_size[s] = size;
        }
        self.sync_slot_mirrors();
        Ok(())
    }

    // Ensures `bytes` fits in the current slot's dynamic vertex buffer; schedules growth for the next frame when past capacity or high-water mark.
    fn dyn_ensure_room(&mut self, bytes: usize) -> bool {
        let slot = self.frame_slot;
        let cap = self.dyn_size[slot];
        let need = self.dyn_cursor + bytes;
        if need > self.dyn_needed {
            self.dyn_needed = need;
        }
        // Proactive high-water bump at 75% so the next frame grows smoothly without dropping draws.
        if need > cap * 3 / 4 && cap < DYNAMIC_MAX_BYTES {
            let mut next = cap.max(DYNAMIC_BYTES) * 2;
            while next < need && next < DYNAMIC_MAX_BYTES {
                next *= 2;
            }
            if next > DYNAMIC_MAX_BYTES {
                next = DYNAMIC_MAX_BYTES;
            }
            if next > self.dyn_target {
                self.dyn_target = next;
            }
        }
        if need <= cap {
            return true;
        }
        let mut next = cap.max(DYNAMIC_BYTES);
        while next < need && next < DYNAMIC_MAX_BYTES {
            next *= 2;
        }
        if next > DYNAMIC_MAX_BYTES {
            next = DYNAMIC_MAX_BYTES;
        }
        if next > self.dyn_target {
            self.dyn_target = next;
        }
        if cap >= DYNAMIC_MAX_BYTES {
            self.dynamic_overflow = true;
        }
        false
    }

    // Grows slot `s`'s dynamic buffer (fence[s] has just been waited, so the old buffer is idle).
    fn grow_dynamic_slot(&mut self, s: usize) -> Result<(), String> {
        let target = self.dyn_target.min(DYNAMIC_MAX_BYTES);
        if self.dyn_size[s] >= target {
            return Ok(());
        }
        let (b, m, _f) = self.create_buffer(target as u64, BUFFER_USAGE_VERTEX_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
        let p = match self.map(m) {
            Ok(p) => p,
            Err(e) => {
                self.destroy_buffer(b, m);
                return Err(e);
            }
        };
        let (old_b, old_m) = (self.dyn_bufs[s], self.dyn_mems[s]);
        self.destroy_buffer(old_b, old_m);
        self.dyn_bufs[s] = b;
        self.dyn_mems[s] = m;
        self.dyn_ptrs[s] = p;
        self.dyn_size[s] = target;
        self.sync_slot_mirrors();
        Ok(())
    }

    // ---- clouds (clouds.rs) ----------------------------------------------------------------------------------------

    // With FANG_VK_CLOUDS=1: the two noise textures, the parameter buffers and the pass itself.
    fn create_clouds(&mut self) -> Result<(), String> {
        if !self.cloud.on {
            return Ok(());
        }
        let frames = self.active_frames();
        let n = (clouds::WEATHER_N + 2) as i32;
        let weather = self.texture_create(n, n, FORMAT_R8G8B8A8_UNORM)?;
        self.texture_upload(weather, &clouds::weather_map())?;
        let a = clouds::ATLAS_SIZE as i32;
        let atlas = self.texture_create(a, a, FORMAT_R8G8B8A8_UNORM)?;
        self.texture_upload(atlas, &clouds::noise_atlas())?;
        for s in 0..frames {
            let (b, m, _f) = self.create_buffer(clouds::PARAM_BYTES as u64, BUFFER_USAGE_UNIFORM_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
            self.cloud.ubo[s] = b;
            self.cloud.ubo_mem[s] = m;
            self.cloud.ubo_ptr[s] = self.map(m)?;
        }
        let (wv, av) = (self.textures[weather].view, self.textures[atlas].view);
        self.cloud.create(self.device, self.pipeline_cache, self.render_pass, self.samples, self.modules[2], self.sampler, wv, av, frames)?;
        self.cloud.frame_targets(self.device, self.depth_view)?;
        if self.look.on {
            let n = clouds::SHADE_SIDE;
            let (i, m, v) = self.create_image_sized(FORMAT_R8G8B8A8_UNORM, SAMPLE_COUNT_1_BIT, IMAGE_USAGE_COLOR_ATTACHMENT_BIT | IMAGE_USAGE_SAMPLED_BIT, IMAGE_ASPECT_COLOR_BIT, n, n)?;
            self.cloud.shade_image = i;
            self.cloud.shade_mem = m;
            self.cloud.shade_view = v;
            let (layout, sets) = self.look_set();
            self.cloud.create_look(self.device, self.pipeline_cache, self.modules[2], layout, sets)?;
            self.look_shade(v);
        }
        Ok(())
    }

    // Is the cloud layer on (FANG_VK_CLOUDS=1)? Then the host gives its anchor each frame and lets the far pass write depth.
    pub fn clouds_on(&self) -> bool {
        self.cloud.on
    }

    // Where the renderer's origin lies in the world (renderer units) and the game's time in seconds (CloudPass::anchor).
    pub fn cloud_anchor(&mut self, x: f64, z: f64, time: f64) {
        self.cloud.anchor(x, z, time);
    }

    // How much of the sky a day without bad weather covers with clouds from now on (None: the usual), and how far the weather closes it, 0 to 1.
    // Before begin_frame.
    pub fn close_sky(&mut self, fair: Option<f32>, closed: f32) {
        self.cloud.close(fair, closed);
    }

    // Draws the clouds, once a frame, when the opaque scene is complete: before the see-through draw or the overlay.
    fn cloud_pass(&mut self) {
        self.water_flush();
        if self.in_frame {
            self.marks.mark(self.cmd, marks::SCENE);
        }
        if self.cloud.on && !self.cloud.done && self.in_frame {
            self.cloud.record(self.cmd, self.frame_slot);
            self.bound_pipe = BOUND_FAR; // not a scenery pipeline: the next one binds its own
            self.bound_vb_block = usize::MAX;
            self.look_set_bound = false;
        }
        self.wire_flush();
        self.glass_flush();
    }

    // ---- textures and the far pass ---------------------------------------------------------------------------------
    //
    // Textures: 2D images the shaders sample (one mip level, linear filtering, clamped at the edges: one sampler shared by all).
    // texture_create makes one (filled with zeros), texture_upload replaces its whole content, any number of times, between frames
    // or inside one; texture_upload_rows replaces it from rows collected over several calls, without waiting for the GPU (for content
    // spread over frames); texture_release frees it, and whatever is left is freed with the Gpu. They do not depend on the frame size, so a
    // window resize leaves them alone.
    //
    // The far pass: one extra pipeline (shaders/sky.vert's screen-covering triangle and shaders/far.frag) with its own pipeline layout:
    // the same push constants as the scenery layout and one descriptor set: bindings 0, 1, 3 and 4 are combined image samplers (far_set
    // picks the textures), binding 2 is a 512-byte uniform buffer (draw_far writes it).

    // The optimal-tiling features the device reports for a format.
    fn format_features(&self, format: u32) -> u32 {
        let mut p = VkFormatProperties { linear_tiling_features: 0, optimal_tiling_features: 0, buffer_features: 0 };
        // SAFETY: valid physical device and out pointer
        unsafe { vkGetPhysicalDeviceFormatProperties(self.phys, format, &mut p) };
        p.optimal_tiling_features
    }

    // Can a texture of this format be sampled with linear filtering and filled by a copy?
    fn texture_format_ok(&self, format: u32) -> bool {
        let need = FORMAT_FEATURE_SAMPLED_IMAGE_BIT | FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT | FORMAT_FEATURE_TRANSFER_DST_BIT;
        self.format_features(format) & need == need
    }

    // The format textures of height values should have: R16_UNORM (16-bit, filtered) if the device samples it with linear filtering,
    // else R32_SFLOAT, else RGBA8 with the height packed in two channels: the red channel is the high byte and the green channel the
    // low byte of a 16-bit value (the shader reads red + green / 256 in units of 1/255, so a shader that only wants a rough height can
    // use the red channel). Decided at start-up, see the line fangvk prints.
    pub fn height_format(&self) -> u32 {
        self.height_fmt
    }

    // The largest push-constant block and the largest uniform-buffer range the device allows (bytes).
    pub fn limits(&self) -> (u32, u32) {
        (self.push_limit, self.ubo_limit)
    }

    fn create_far(&mut self) -> Result<(), String> {
        if (self.ubo_limit as usize) < FAR_PARAM_BYTES {
            return Err(format!("{} allows uniform buffers of only {} bytes", self.device_name, self.ubo_limit));
        }
        self.modules[7] = self.shader_module(&spv::FAR_FRAG)?;

        // which formats the device can sample, and so which one holds heights
        let feats16 = self.format_features(FORMAT_R16_UNORM);
        let feats32 = self.format_features(FORMAT_R32_SFLOAT);
        let sampled = FORMAT_FEATURE_SAMPLED_IMAGE_BIT;
        let linear = FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT;
        let ok16 = self.texture_format_ok(FORMAT_R16_UNORM);
        let ok32 = self.texture_format_ok(FORMAT_R32_SFLOAT);
        let mut chosen = "RGBA8 (height in two channels)";
        self.height_fmt = FORMAT_R8G8B8A8_UNORM;
        if ok16 {
            self.height_fmt = FORMAT_R16_UNORM;
            chosen = "R16_UNORM";
        } else if ok32 {
            self.height_fmt = FORMAT_R32_SFLOAT;
            chosen = "R32_SFLOAT";
        }
        // FANG_VK_HEIGHTFMT=r32|rgba8 takes a lesser format, to try the paths a device that filters R16_UNORM never reaches
        if let Ok(v) = std::env::var("FANG_VK_HEIGHTFMT") {
            if v == "r32" && ok32 {
                self.height_fmt = FORMAT_R32_SFLOAT;
                chosen = "R32_SFLOAT (FANG_VK_HEIGHTFMT)";
            } else if v == "rgba8" {
                self.height_fmt = FORMAT_R8G8B8A8_UNORM;
                chosen = "RGBA8 (height in two channels) (FANG_VK_HEIGHTFMT)";
            }
        }
        eprintln!(
            "fangvk: height textures: R16_UNORM sampled {} linear {}, R32_SFLOAT sampled {} linear {}; using {}; maxPushConstantsSize {}, maxUniformBufferRange {}",
            feats16 & sampled != 0,
            feats16 & linear != 0,
            feats32 & sampled != 0,
            feats32 & linear != 0,
            chosen,
            self.push_limit,
            self.ubo_limit
        );

        // the sampler: linear, clamp to edge, no mipmaps, no anisotropy
        let sinfo = VkSamplerCreateInfo {
            s_type: STRUCTURE_TYPE_SAMPLER_CREATE_INFO,
            p_next: null(),
            flags: 0,
            mag_filter: FILTER_LINEAR,
            min_filter: FILTER_LINEAR,
            mipmap_mode: SAMPLER_MIPMAP_MODE_NEAREST,
            address_mode_u: SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            address_mode_v: SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            address_mode_w: SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            mip_lod_bias: 0.0,
            anisotropy_enable: FALSE,
            max_anisotropy: 1.0,
            compare_enable: FALSE,
            compare_op: COMPARE_OP_NEVER,
            min_lod: 0.0,
            max_lod: 0.0,
            border_color: BORDER_COLOR_FLOAT_TRANSPARENT_BLACK,
            unnormalized_coordinates: FALSE,
        };
        let mut sampler: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateSampler(self.device, &sinfo, null(), &mut sampler) };
        vk("vkCreateSampler", r)?;
        self.sampler = sampler;

        // the descriptor set layout: four textures and the parameter block, all for the fragment stage
        let bindings: [VkDescriptorSetLayoutBinding; 5] = [
            VkDescriptorSetLayoutBinding { binding: 0, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
            VkDescriptorSetLayoutBinding { binding: 4, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
            VkDescriptorSetLayoutBinding { binding: 1, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
            VkDescriptorSetLayoutBinding { binding: 2, descriptor_type: DESCRIPTOR_TYPE_UNIFORM_BUFFER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
            VkDescriptorSetLayoutBinding { binding: 3, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
        ];
        let sl_info = VkDescriptorSetLayoutCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, p_next: null(), flags: 0, binding_count: 5, p_bindings: bindings.as_ptr() };
        let mut set_layout: u64 = 0;
        // SAFETY: valid device; `bindings` outlives the call
        let r = unsafe { vkCreateDescriptorSetLayout(self.device, &sl_info, null(), &mut set_layout) };
        vk("vkCreateDescriptorSetLayout", r)?;
        self.set_layout = set_layout;

        // the pipeline layout: the scenery layout's push constants (so they stay valid across the two) and the set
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
        self.far_layout = layout;

        // the pool and the sets (one per active frame slot)
        let frames = self.active_frames();
        let fc = frames as u32;
        let sizes: [VkDescriptorPoolSize; 2] = [
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 4 * fc },
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_UNIFORM_BUFFER, descriptor_count: fc },
        ];
        let pinfo = VkDescriptorPoolCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, p_next: null(), flags: 0, max_sets: fc, pool_size_count: 2, p_pool_sizes: sizes.as_ptr() };
        let mut pool: u64 = 0;
        // SAFETY: valid device; `pinfo` and `sizes` outlive the call
        let r = unsafe { vkCreateDescriptorPool(self.device, &pinfo, null(), &mut pool) };
        vk("vkCreateDescriptorPool", r)?;
        self.desc_pool = pool;
        let set_layouts: [u64; FRAMES] = [set_layout; FRAMES];
        let ainfo = VkDescriptorSetAllocateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, p_next: null(), descriptor_pool: pool, descriptor_set_count: fc, p_set_layouts: set_layouts.as_ptr() };
        let mut alloc_sets: [u64; FRAMES] = [0; FRAMES];
        // SAFETY: valid device; the pool has room for `fc` sets, `set_layouts` outlives the call
        let r = unsafe { vkAllocateDescriptorSets(self.device, &ainfo, alloc_sets.as_mut_ptr()) };
        vk("vkAllocateDescriptorSets", r)?;
        self.desc_set = alloc_sets;

        // the parameter blocks (binding 2 never changes: only its content does), zeroed
        for s in 0..frames {
            let (b, m, _f) = self.create_buffer(FAR_PARAM_BYTES as u64, BUFFER_USAGE_UNIFORM_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
            self.far_buf[s] = b;
            self.far_mem[s] = m;
            self.far_ptr[s] = self.map(m)?;
            // SAFETY: the buffer is mapped whole and holds FAR_PARAM_BYTES bytes
            unsafe { std::ptr::write_bytes(self.far_ptr[s], 0u8, FAR_PARAM_BYTES) };
            let binfo = VkDescriptorBufferInfo { buffer: b, offset: 0, range: FAR_PARAM_BYTES as u64 };
            let write = VkWriteDescriptorSet {
                s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                p_next: null(),
                dst_set: alloc_sets[s],
                dst_binding: 2,
                dst_array_element: 0,
                descriptor_count: 1,
                descriptor_type: DESCRIPTOR_TYPE_UNIFORM_BUFFER,
                p_image_info: null(),
                p_buffer_info: &binfo,
                p_texel_buffer_view: null(),
            };
            // SAFETY: valid device; the set is not in use (nothing was recorded yet); `write` and `binfo` outlive the call
            unsafe { vkUpdateDescriptorSets(self.device, 1, &write, 0, null()) };
        }

        self.create_far_pipeline()
    }

    // The far pipeline: the sky's state (screen-covering triangle, no depth test or write, no blending, the same multisampling with
    // sample shading off) with the far fragment shader and its own layout.
    fn create_far_pipeline(&mut self) -> Result<(), String> {
        let entry = b"main\0".as_ptr();
        let stages: [VkPipelineShaderStageCreateInfo; 2] = [
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_VERTEX_BIT, module: self.modules[2], p_name: entry, p_specialization_info: null() },
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_FRAGMENT_BIT, module: self.modules[7], p_name: entry, p_specialization_info: null() },
        ];
        let vin = VkPipelineVertexInputStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            vertex_binding_description_count: 0,
            p_vertex_binding_descriptions: null(),
            vertex_attribute_description_count: 0,
            p_vertex_attribute_descriptions: null(),
        };
        let assembly = VkPipelineInputAssemblyStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, p_next: null(), flags: 0, topology: PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, primitive_restart_enable: FALSE };
        // viewport and scissor are dynamic (set in begin_frame); these values are placeholders
        let viewport = VkViewport { x: 0.0, y: 0.0, width: self.width as f32, height: self.height as f32, min_depth: 0.0, max_depth: 1.0 };
        let scissor = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: self.width as u32, height: self.height as u32 } };
        let dynamic_states: [u32; 2] = [DYNAMIC_STATE_VIEWPORT, DYNAMIC_STATE_SCISSOR];
        let dstate = VkPipelineDynamicStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, p_next: null(), flags: 0, dynamic_state_count: 2, p_dynamic_states: dynamic_states.as_ptr() };
        let vstate = VkPipelineViewportStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, p_next: null(), flags: 0, viewport_count: 1, p_viewports: &viewport, scissor_count: 1, p_scissors: &scissor };
        let raster = VkPipelineRasterizationStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            depth_clamp_enable: FALSE,
            rasterizer_discard_enable: FALSE,
            polygon_mode: POLYGON_MODE_FILL,
            cull_mode: CULL_MODE_NONE,
            front_face: FRONT_FACE_COUNTER_CLOCKWISE,
            depth_bias_enable: FALSE,
            depth_bias_constant_factor: 0.0,
            depth_bias_clamp: 0.0,
            depth_bias_slope_factor: 0.0,
            line_width: 1.0,
        };
        let multisample = VkPipelineMultisampleStateCreateInfo {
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
        let keep = VkStencilOpState { fail_op: STENCIL_OP_KEEP, pass_op: STENCIL_OP_KEEP, depth_fail_op: STENCIL_OP_KEEP, compare_op: COMPARE_OP_ALWAYS, compare_mask: 0, write_mask: 0, reference: 0 };
        let depth = VkPipelineDepthStencilStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            // the pass always passes (it covers the screen) and writes the depth its shader gives: 0 (the cleared value) unless the
            // host asked for the ground's depth (far.frag); a write needs the test enabled, so the test is on with ALWAYS
            depth_test_enable: TRUE,
            depth_write_enable: TRUE,
            depth_compare_op: COMPARE_OP_ALWAYS,
            depth_bounds_test_enable: FALSE,
            stencil_test_enable: FALSE,
            front: keep,
            back: keep,
            min_depth_bounds: 0.0,
            max_depth_bounds: 1.0,
        };
        let blend_att = VkPipelineColorBlendAttachmentState {
            blend_enable: FALSE,
            src_color_blend_factor: BLEND_FACTOR_ONE,
            dst_color_blend_factor: BLEND_FACTOR_ZERO,
            color_blend_op: BLEND_OP_ADD,
            src_alpha_blend_factor: BLEND_FACTOR_ONE,
            dst_alpha_blend_factor: BLEND_FACTOR_ZERO,
            alpha_blend_op: BLEND_OP_ADD,
            color_write_mask: COLOR_COMPONENT_R_BIT | COLOR_COMPONENT_G_BIT | COLOR_COMPONENT_B_BIT | COLOR_COMPONENT_A_BIT,
        };
        let blend = VkPipelineColorBlendStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            logic_op_enable: FALSE,
            logic_op: LOGIC_OP_COPY,
            attachment_count: 1,
            p_attachments: &blend_att,
            blend_constants: [0.0; 4],
        };
        let info = VkGraphicsPipelineCreateInfo {
            s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            stage_count: 2,
            p_stages: stages.as_ptr(),
            p_vertex_input_state: &vin,
            p_input_assembly_state: &assembly,
            p_tessellation_state: null(),
            p_viewport_state: &vstate,
            p_rasterization_state: &raster,
            p_multisample_state: &multisample,
            p_depth_stencil_state: &depth,
            p_color_blend_state: &blend,
            p_dynamic_state: &dstate as *const VkPipelineDynamicStateCreateInfo as *const u8,
            layout: self.far_layout,
            render_pass: self.render_pass,
            subpass: 0,
            base_pipeline_handle: 0,
            base_pipeline_index: -1,
        };
        let mut pipe: u64 = 0;
        // SAFETY: the info and all it points to (locals above) live until the call returns
        let r = unsafe { vkCreateGraphicsPipelines(self.device, self.pipeline_cache, 1, &info, null(), &mut pipe) };
        self.pipe_far = pipe;
        vk("vkCreateGraphicsPipelines", r)
    }

    // Waits for a specific frame slot if it is currently submitted on the queue.
    fn wait_slot(&mut self, slot: usize) -> Result<u64, String> {
        if !self.submitted[slot] {
            return Ok(0);
        }
        let tw = Instant::now();
        let f = self.fence[slot];
        self.wait_fence(f)?;
        self.submitted[slot] = false;
        let waited_us = tw.elapsed().as_micros() as u64;
        if let Some(st) = self.staging_slot_for_frame[slot].take() {
            self.staging_in_flight[st] = false;
        }
        let bit = !(1u8 << (slot as u8));
        for k in 0..self.textures.len() {
            self.textures[k].rows_sent_mask &= bit;
        }
        self.free_pending(slot);
        Ok(waited_us)
    }

    // Waits for all frames submitted without being waited for (windowed mode), so that what they used can be changed.
    fn settle(&mut self) -> Result<(), String> {
        for s in 0..FRAMES {
            self.wait_slot(s)?;
        }
        self.free_pending_all();
        Ok(())
    }

    // Makes the current staging buffer at least `bytes` bytes large (the queue has to be idle and no copies queued).
    fn ensure_staging(&mut self, bytes: usize) -> Result<(), String> {
        let cur = self.staging_cur;
        if self.staging_buf[cur] != 0 && self.staging_size[cur] >= bytes {
            return Ok(());
        }
        let (b, m) = (self.staging_buf[cur], self.staging_mem[cur]);
        self.destroy_buffer(b, m);
        self.staging_buf[cur] = 0;
        self.staging_mem[cur] = 0;
        self.staging_ptr[cur] = std::ptr::null_mut();
        self.staging_size[cur] = 0;
        self.staging_used = 0;
        let size = STAGING_BYTES.max((bytes + 0xfffff) & !0xfffff);
        let visible = MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT;
        let (b, m, _f) = self.create_buffer(size as u64, BUFFER_USAGE_TRANSFER_SRC_BIT, visible, 0)?;
        let p = match self.map(m) {
            Ok(p) => p,
            Err(e) => {
                self.destroy_buffer(b, m);
                return Err(e);
            }
        };
        self.staging_buf[cur] = b;
        self.staging_mem[cur] = m;
        self.staging_ptr[cur] = p;
        self.staging_size[cur] = size;
        Ok(())
    }

    // Creates a 2D texture of width x height texels, filled with zeros. `format` is FORMAT_R8G8B8A8_UNORM (colour),
    // FORMAT_R16_UNORM or FORMAT_R32_SFLOAT (use height_format() to know which one the device samples with linear filtering), and
    // anything else (or a format the device does not filter linearly) is an error.
    pub fn texture_create(&mut self, width: i32, height: i32, format: u32) -> Result<TextureId, String> {
        let tb = texel_bytes(format);
        if tb == 0 {
            return Err(format!("texture format {} is not one texture_create accepts", format));
        }
        if width < 1 || height < 1 || width > 16384 || height > 16384 {
            return Err(format!("unsupported texture size {}x{}", width, height));
        }
        if !self.texture_format_ok(format) {
            return Err(format!("{} cannot sample texture format {} with linear filtering", self.device_name, format));
        }
        let (image, mem, view) = self.create_image_sized(format, SAMPLE_COUNT_1_BIT, IMAGE_USAGE_SAMPLED_BIT | IMAGE_USAGE_TRANSFER_DST_BIT, IMAGE_ASPECT_COLOR_BIT, width, height)?;
        let slot = TextureSlot { live: true, ready: false, image: image, mem: mem, view: view, width: width, height: height, format: format, bytes: (width as usize) * (height as usize) * tb, rows_buf: 0, rows_mem: 0, rows_ptr: std::ptr::null_mut(), rows_filled: 0, rows_due: false, rows_sent_mask: 0 };
        let id = match self.tex_free.pop() {
            Some(i) => {
                self.textures[i] = slot;
                i
            }
            None => {
                self.textures.push(slot);
                self.textures.len() - 1
            }
        };
        // the first transition (and a defined content)
        let zeros: Vec<u8> = vec![0u8; self.textures[id].bytes];
        if let Err(e) = self.texture_upload(id, &zeros) {
            self.destroy_texture_image(id);
            self.tex_free.push(id);
            return Err(e);
        }
        Ok(id)
    }

    // Destroys the image of a texture slot (the GPU must be done with it).
    fn destroy_texture_image(&mut self, id: usize) {
        let (image, mem, view) = (self.textures[id].image, self.textures[id].mem, self.textures[id].view);
        self.textures[id].live = false;
        self.textures[id].image = 0;
        self.textures[id].mem = 0;
        self.textures[id].view = 0;
        let (rows_buf, rows_mem) = (self.textures[id].rows_buf, self.textures[id].rows_mem);
        self.textures[id].rows_buf = 0;
        self.textures[id].rows_mem = 0;
        self.textures[id].rows_ptr = std::ptr::null_mut();
        if self.device == 0 {
            return;
        }
        self.destroy_buffer(rows_buf, rows_mem);
        // SAFETY: made from this device; callers make sure no submitted work uses them
        unsafe {
            vkDestroyImageView(self.device, view, null());
            vkDestroyImage(self.device, image, null());
        }
        self.free_memory(mem);
    }

    // Frees a texture. Not while it is bound to the far pass (call far_set with other textures first), not inside a frame.
    // Returns false if it was not freed.
    pub fn texture_release(&mut self, id: TextureId) -> bool {
        if self.in_frame || id >= self.textures.len() || !self.textures[id].live {
            return false;
        }
        if self.far_bound && (self.far_color == id || self.far_height == id || self.far_lakes == id || self.far_fine == id) {
            return false;
        }
        if self.settle().is_err() {
            return false;
        }
        self.destroy_texture_image(id);
        self.tex_free.push(id);
        true
    }

    // The size and format of a texture, or None for an id that is not a live texture.
    pub fn texture_info(&self, id: TextureId) -> Option<(i32, i32, u32)> {
        if id >= self.textures.len() || !self.textures[id].live {
            return None;
        }
        Some((self.textures[id].width, self.textures[id].height, self.textures[id].format))
    }

    // Replaces the whole content of a texture with `data`: width * height texels in the texture's format, rows from the top, no
    // padding (4 bytes a texel for RGBA8 and R32_SFLOAT, 2 for R16_UNORM, little endian). The copy goes through the staging buffer and
    // is waited for, so the data is not needed afterwards. Callable between frames or inside one (draws recorded earlier in
    // the frame then show the new content too, because the frame is submitted afterwards).
    pub fn texture_upload(&mut self, id: TextureId, data: &[u8]) -> Result<(), String> {
        if id >= self.textures.len() || !self.textures[id].live {
            return Err(format!("texture_upload: {} is not a texture", id));
        }
        let bytes = self.textures[id].bytes;
        if data.len() != bytes {
            return Err(format!("texture_upload: {} bytes for a texture of {} bytes ({}x{})", data.len(), bytes, self.textures[id].width, self.textures[id].height));
        }
        // rows still being collected are older than this
        self.textures[id].rows_filled = 0;
        self.textures[id].rows_due = false;
        // a frame still on the queue may be sampling the texture; queued mesh copies use the staging buffer
        self.settle()?;
        self.flush_uploads()?;
        self.ensure_staging(bytes)?;
        let cur = self.staging_cur;
        // SAFETY: the staging buffer is mapped whole, holds at least `bytes` bytes, and no copy is queued; `data` has `bytes` bytes
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), self.staging_ptr[cur], bytes) };
        let image = self.textures[id].image;
        let first = !self.textures[id].ready;
        let range = VkImageSubresourceRange { aspect_mask: IMAGE_ASPECT_COLOR_BIT, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
        let to_dst = VkImageMemoryBarrier {
            s_type: STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            p_next: null(),
            src_access_mask: if first { 0 } else { ACCESS_SHADER_READ_BIT },
            dst_access_mask: ACCESS_TRANSFER_WRITE_BIT,
            old_layout: if first { IMAGE_LAYOUT_UNDEFINED } else { IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL },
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
            image_extent: extent3(self.textures[id].width, self.textures[id].height),
        };
        let xfer = self.xfer_cmd[self.frame_slot];
        let begin = VkCommandBufferBeginInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, p_next: null(), flags: COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, p_inheritance_info: null() };
        // SAFETY: the transfer command buffer is idle (settle() waited for all frames and every use waits for xfer_fence)
        let r = unsafe { vkBeginCommandBuffer(xfer, &begin) };
        vk("vkBeginCommandBuffer", r)?;
        let src_stage = if first { PIPELINE_STAGE_TOP_OF_PIPE_BIT } else { PIPELINE_STAGE_FRAGMENT_SHADER_BIT };
        // SAFETY: recording; the image is in the old layout of the first barrier (nothing uses it: the queue is idle); the copy
        // region is inside both the staging buffer (it holds `bytes` bytes) and the image
        unsafe {
            vkCmdPipelineBarrier(xfer, src_stage, PIPELINE_STAGE_TRANSFER_BIT, 0, 0, std::ptr::null(), 0, std::ptr::null(), 1, &to_dst);
            vkCmdCopyBufferToImage(xfer, self.staging_buf[cur], image, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &region);
            vkCmdPipelineBarrier(xfer, PIPELINE_STAGE_TRANSFER_BIT, PIPELINE_STAGE_FRAGMENT_SHADER_BIT, 0, 0, std::ptr::null(), 0, std::ptr::null(), 1, &to_read);
        }
        // SAFETY: the command buffer is recording
        let r = unsafe { vkEndCommandBuffer(xfer) };
        vk("vkEndCommandBuffer", r)?;
        let cmds: [VkCommandBuffer; 1] = [xfer];
        let submit = VkSubmitInfo {
            s_type: STRUCTURE_TYPE_SUBMIT_INFO,
            p_next: null(),
            wait_semaphore_count: 0,
            p_wait_semaphores: null(),
            p_wait_dst_stage_mask: null(),
            command_buffer_count: 1,
            p_command_buffers: cmds.as_ptr(),
            signal_semaphore_count: 0,
            p_signal_semaphores: null(),
        };
        // SAFETY: the submit info points at live locals; the fence is unsignaled
        let r = unsafe { vkQueueSubmit(self.queue, 1, &submit, self.xfer_fence) };
        vk("vkQueueSubmit", r)?;
        self.textures[id].ready = true;
        self.wait_fence(self.xfer_fence)
    }

    // Replaces a texture's content from rows collected over several calls, for content too large to replace in one frame. `data` is a
    // whole number of rows (laid out as for texture_upload) starting at row `y`, which is 0 (starting over) or where the last call
    // ended. The bytes go into a staging buffer of the texture's own; once the last row is in, the next begin_frame copies the whole
    // image at the head of its command buffer, ahead of the render pass, so that frame and every later one see it (until then the
    // texture keeps its content). Nothing waits for the GPU unless a new start comes while the copy of the one before is still on the
    // queue. The copy is of the whole image because a queue may allow no other (a transfer granularity of 0, as dzn's reports).
    // Between frames only.
    pub fn texture_upload_rows(&mut self, id: TextureId, y: i32, data: &[u8]) -> Result<(), String> {
        if self.in_frame {
            return Err("texture_upload_rows called inside a frame".to_string());
        }
        if id >= self.textures.len() || !self.textures[id].live {
            return Err(format!("texture_upload_rows: {} is not a texture", id));
        }
        let height = self.textures[id].height;
        let bytes = self.textures[id].bytes;
        let row = bytes / (height as usize);
        if data.is_empty() || data.len() % row != 0 || (y != 0 && y != self.textures[id].rows_filled) || y < 0 || (y as usize) + data.len() / row > (height as usize) {
            return Err(format!("texture_upload_rows: {} bytes at row {} of a texture of {} rows of {} bytes with {} rows collected", data.len(), y, height, row, self.textures[id].rows_filled));
        }
        if self.textures[id].rows_sent_mask != 0 {
            self.settle()?;
            self.textures[id].rows_sent_mask = 0;
        }
        if self.textures[id].rows_buf == 0 {
            let visible = MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT;
            let (b, m, _f) = self.create_buffer(bytes as u64, BUFFER_USAGE_TRANSFER_SRC_BIT, visible, 0)?;
            let p = match self.map(m) {
                Ok(p) => p,
                Err(e) => {
                    self.destroy_buffer(b, m);
                    return Err(e);
                }
            };
            self.textures[id].rows_buf = b;
            self.textures[id].rows_mem = m;
            self.textures[id].rows_ptr = p;
        }
        // SAFETY: the buffer is mapped whole and holds `bytes` bytes, the rows are inside it, and no frame on the queue reads it
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), self.textures[id].rows_ptr.add((y as usize) * row), data.len()) };
        self.textures[id].rows_filled = y + ((data.len() / row) as i32);
        self.textures[id].rows_due = self.textures[id].rows_filled == height;
        Ok(())
    }

    // Records the copies of the textures whose rows are all in (the frame's command buffer: recording, outside a render pass).
    fn record_rows(&mut self) {
        for id in 0..self.textures.len() {
            if !self.textures[id].live || !self.textures[id].rows_due {
                continue;
            }
            let image = self.textures[id].image;
            let buffer = self.textures[id].rows_buf;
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
                image_extent: extent3(self.textures[id].width, self.textures[id].height),
            };
            // SAFETY: recording outside a render pass; the image is in SHADER_READ_ONLY_OPTIMAL (every texture is between uploads); the
            // buffer holds the whole image
            unsafe {
                vkCmdPipelineBarrier(self.cmd, PIPELINE_STAGE_FRAGMENT_SHADER_BIT, PIPELINE_STAGE_TRANSFER_BIT, 0, 0, std::ptr::null(), 0, std::ptr::null(), 1, &to_dst);
                vkCmdCopyBufferToImage(self.cmd, buffer, image, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &region);
                vkCmdPipelineBarrier(self.cmd, PIPELINE_STAGE_TRANSFER_BIT, PIPELINE_STAGE_FRAGMENT_SHADER_BIT, 0, 0, std::ptr::null(), 0, std::ptr::null(), 1, &to_read);
            }
            self.textures[id].rows_due = false;
            self.textures[id].rows_filled = 0;
            self.textures[id].rows_sent_mask |= 1u8 << (self.frame_slot as u8);
        }
    }

    // Binds the far pass's textures: `color` (binding 0), `height` (binding 1), the lake table (binding 3) and the fine heights (binding 4). May be called again
    // with other textures, between frames (an Err inside one). Until it has been called, draw_far draws nothing. It does not wait for the GPU: the next
    // begin_frame puts the textures in the descriptor set, once the frame before it is done with the set.
    pub fn far_set(&mut self, color: TextureId, height: TextureId, lakes: TextureId, fine: TextureId) -> Result<(), String> {
        if self.in_frame {
            return Err("far_set called inside a frame".to_string());
        }
        if color >= self.textures.len() || !self.textures[color].live || height >= self.textures.len() || !self.textures[height].live || lakes >= self.textures.len() || !self.textures[lakes].live || fine >= self.textures.len() || !self.textures[fine].live {
            return Err("far_set: not a texture".to_string());
        }
        self.far_color = color;
        self.far_height = height;
        self.far_lakes = lakes;
        self.far_fine = fine;
        self.far_bound = true;
        self.far_dirty = [true; FRAMES];
        Ok(())
    }

    // Writes far_set's textures into slot `slot`'s far descriptor set. No submitted or recording frame may be using that slot (begin_frame).
    fn write_far_set(&mut self, slot: usize) {
        let (color, height, lakes, fine) = (self.far_color, self.far_height, self.far_lakes, self.far_fine);
        let infos: [VkDescriptorImageInfo; 4] = [
            VkDescriptorImageInfo { sampler: self.sampler, image_view: self.textures[color].view, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL },
            VkDescriptorImageInfo { sampler: self.sampler, image_view: self.textures[height].view, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL },
            VkDescriptorImageInfo { sampler: self.sampler, image_view: self.textures[lakes].view, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL },
            VkDescriptorImageInfo { sampler: self.sampler, image_view: self.textures[fine].view, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL },
        ];
        let dst = self.desc_set[slot];
        let writes: [VkWriteDescriptorSet; 4] = [
            VkWriteDescriptorSet {
                s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                p_next: null(),
                dst_set: dst,
                dst_binding: 0,
                dst_array_element: 0,
                descriptor_count: 1,
                descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
                p_image_info: &infos[0],
                p_buffer_info: null(),
                p_texel_buffer_view: null(),
            },
            VkWriteDescriptorSet {
                s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                p_next: null(),
                dst_set: dst,
                dst_binding: 1,
                dst_array_element: 0,
                descriptor_count: 1,
                descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
                p_image_info: &infos[1],
                p_buffer_info: null(),
                p_texel_buffer_view: null(),
            },
            VkWriteDescriptorSet {
                s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                p_next: null(),
                dst_set: dst,
                dst_binding: 3,
                dst_array_element: 0,
                descriptor_count: 1,
                descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
                p_image_info: &infos[2],
                p_buffer_info: null(),
                p_texel_buffer_view: null(),
            },
            VkWriteDescriptorSet {
                s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                p_next: null(),
                dst_set: dst,
                dst_binding: 4,
                dst_array_element: 0,
                descriptor_count: 1,
                descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
                p_image_info: &infos[3],
                p_buffer_info: null(),
                p_texel_buffer_view: null(),
            },
        ];
        // SAFETY: valid device; the set is not in use (slot's fence was waited in begin_frame); `writes` and `infos` outlive the call
        unsafe { vkUpdateDescriptorSets(self.device, 4, writes.as_ptr(), 0, null()) };
        self.far_dirty[slot] = false;
    }

    // Draws the far pass: one screen-covering triangle that the far shader fills, no depth test or write (what is drawn after it,
    // the scenery, covers it). Call it right after begin_frame, before any scenery draw. `params` (at most 512 bytes) become the
    // far shader's uniform block (the rest of the block is zero); there is one block per frame, so a second call in the same frame
    // does nothing. Returns false (and draws nothing) outside a frame, before far_set, for more than 512 bytes or a second call.
    pub fn draw_far(&mut self, params: &[u8]) -> bool {
        if !self.in_frame || !self.far_bound || self.far_drawn || params.len() > FAR_PARAM_BYTES {
            return false;
        }
        let slot = self.frame_slot;
        // SAFETY: far_ptr[slot] maps FAR_PARAM_BYTES bytes, `params` is no longer than that, and the previous frame that read this slot is done
        unsafe {
            std::ptr::write_bytes(self.far_ptr[slot], 0u8, FAR_PARAM_BYTES);
            std::ptr::copy_nonoverlapping(params.as_ptr(), self.far_ptr[slot], params.len());
        }
        let mut pipe = self.pipe_far;
        if self.look.on {
            pipe = self.look_far_pipe();
            let e = self.look_eye();
            // SAFETY: v[13] of the block (far.frag) is inside its FAR_PARAM_BYTES bytes; its w stays the stand-in trees' radius
            unsafe { std::ptr::copy_nonoverlapping(e.as_ptr() as *const u8, self.far_ptr[slot].add(13 * 16), 12) };
        }
        let sets: [u64; 1] = [self.desc_set[slot]];
        // SAFETY: recording inside the render pass; the pipeline belongs to it and its layout to the set, which holds its textures
        // (far_set) in SHADER_READ_ONLY_OPTIMAL and the uniform buffer
        unsafe {
            vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, pipe);
            vkCmdBindDescriptorSets(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.far_layout, 0, 1, sets.as_ptr(), 0, std::ptr::null());
        }
        if self.look.on {
            self.look_bind_far();
        }
        let seen = self.seen_area();
        let all = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: self.scene_w as u32, height: self.scene_h as u32 } };
        // SAFETY: as above; the scissor is dynamic state of every pipeline, and is the whole picture again afterwards
        unsafe {
            if self.square > 0.0 {
                vkCmdSetScissor(self.cmd, 0, 1, &seen);
            }
            vkCmdDraw(self.cmd, 3, 1, 0, 0);
            if self.square > 0.0 {
                vkCmdSetScissor(self.cmd, 0, 1, &all);
            }
        }
        self.far_drawn = true;
        // the next scenery draw binds its own pipeline again
        self.bound_pipe = BOUND_FAR;
        self.bound_vb_block = usize::MAX;
        self.look_set_bound = false;
        true
    }

    // ---- meshes ----------------------------------------------------------------------------------------------------
    //
    // Mesh memory is a pool: a few large blocks (POOL_BLOCK_BYTES, each one buffer on one memory allocation) that meshes are
    // carved out of, so a world of thousands of chunks costs a handful of vkAllocateMemory calls (the driver's limit is a few
    // thousand) and uploading or evicting a chunk allocates nothing from the driver. A released range goes back to its block's free
    // list (merged with its neighbours) and the next mesh that fits reuses it. In host-visible memory a mesh is written straight
    // in; in device-local memory it is copied into the persistent staging buffer and the copies of a frame go to the queue together
    // (flush_uploads, called at begin_frame), one submission and one wait per frame instead of one per mesh.

    // Copies a vertex array into GPU memory for good (until release_mesh). The vertices are in the mesh's own space; draw_mesh
    // places it with an offset. Call between frames (before begin_frame): a mesh uploaded in the middle of a frame is copied at once.
    pub fn upload_mesh(&mut self, verts: &[Vertex]) -> Result<MeshId, String> {
        self.upload_shape(verts, &[])
    }

    // As upload_mesh for a shape that is drawn a great many times (grove_draw, draw_trees): `verts` has each corner once and `index` the number of
    // the corner for each of the triangles' (mesh.rs corners_once), so that the card works out a corner once and not for every triangle
    // round it. Only those two draw such a shape.
    pub fn upload_shape(&mut self, verts: &[Vertex], index: &[u32]) -> Result<MeshId, String> {
        for k in index.iter() {
            if *k as usize >= verts.len() {
                return Err(format!("upload_shape: corner {} of {}", k, verts.len()));
            }
        }
        let plain = if index.is_empty() { verts.len() as u32 } else { 0 };
        let mut slot = MeshSlot { live: true, buffer: 0, block: 0, offset: 0, bytes: 0, vertices: plain, glass_vertices: 0, glass_center: Vec3::ZERO, indices: index.len() as u32, index_at: 0, center: Vec3::ZERO, radius: 0.0 };
        if !verts.is_empty() {
            // bounding sphere: centre of the box, farthest vertex
            let mut lo = Vec3::new(verts[0].pos[0], verts[0].pos[1], verts[0].pos[2]);
            let mut hi = lo;
            for v in verts.iter() {
                lo = Vec3::new(lo.x.min(v.pos[0]), lo.y.min(v.pos[1]), lo.z.min(v.pos[2]));
                hi = Vec3::new(hi.x.max(v.pos[0]), hi.y.max(v.pos[1]), hi.z.max(v.pos[2]));
            }
            let c = (lo + hi) * 0.5;
            let mut m = 0.0f32;
            for v in verts.iter() {
                let l = (Vec3::new(v.pos[0], v.pos[1], v.pos[2]) - c).length_sq();
                if l > m {
                    m = l;
                }
            }
            slot.center = c;
            slot.radius = m.sqrt();
            let mut partitioned: Vec<Vertex> = Vec::new();
            let mut bytes = verts.len() * VERTEX_BYTES;
            let mut src = verts.as_ptr() as *const u8;
            let mut both: Vec<u32> = Vec::new(); // the vertices and then the indices
            if !index.is_empty() {
                for v in verts.iter() {
                    both.extend_from_slice(&vertex_words(v));
                }
                both.extend_from_slice(index);
                bytes = both.len() * 4;
                src = both.as_ptr() as *const u8;
            } else if self.look.on && verts.len() >= 3 && verts.len() % 3 == 0 && verts.chunks_exact(3).any(|tri| is_see_through_glass(&tri[0])) {
                let mut glass: Vec<Vertex> = Vec::new();
                partitioned.reserve(verts.len());
                for tri in verts.chunks_exact(3) {
                    if is_see_through_glass(&tri[0]) {
                        glass.extend_from_slice(tri);
                    } else {
                        partitioned.extend_from_slice(tri);
                    }
                }
                let mut glo = Vec3::new(glass[0].pos[0], glass[0].pos[1], glass[0].pos[2]);
                let mut ghi = glo;
                for v in glass.iter() {
                    glo = Vec3::new(glo.x.min(v.pos[0]), glo.y.min(v.pos[1]), glo.z.min(v.pos[2]));
                    ghi = Vec3::new(ghi.x.max(v.pos[0]), ghi.y.max(v.pos[1]), ghi.z.max(v.pos[2]));
                }
                slot.vertices = partitioned.len() as u32;
                slot.glass_vertices = glass.len() as u32;
                slot.glass_center = (glo + ghi) * 0.5;
                partitioned.extend_from_slice(&glass);
                bytes = partitioned.len() * VERTEX_BYTES;
                src = partitioned.as_ptr() as *const u8;
            }
            let (block, offset, taken) = self.upload_bytes(src, bytes)?;
            slot.index_at = offset + (verts.len() * VERTEX_BYTES) as u64;
            slot.buffer = self.blocks[block].buffer;
            slot.block = block;
            slot.offset = offset;
            slot.bytes = taken;
        }
        if let Some(i) = self.free_slots.pop() {
            self.meshes[i] = slot;
            return Ok(i);
        }
        self.meshes.push(slot);
        Ok(self.meshes.len() - 1)
    }

    // Room for `bytes` bytes in the pool, written from `src`: (block, offset, bytes taken).
    fn upload_bytes(&mut self, src: *const u8, bytes: usize) -> Result<(usize, u64, u64), String> {
        self.work.bytes += bytes as u64;
        let (block, offset, taken) = self.pool_alloc(bytes as u64)?;
        let p = self.blocks[block].ptr;
        if !p.is_null() {
            // SAFETY: the block is mapped whole and [offset, offset + taken) is inside it; `src` has `bytes` bytes
            unsafe { std::ptr::copy_nonoverlapping(src, p.add(offset as usize), bytes) };
            return Ok((block, offset, taken));
        }
        if let Err(e) = self.stage(src, bytes, block, offset) {
            self.pool_free(block, offset, taken);
            return Err(e);
        }
        Ok((block, offset, taken))
    }

    // Finds `bytes` bytes (rounded up to POOL_ALIGN) in a block, or makes a block. (block, offset, bytes taken)
    fn pool_alloc(&mut self, bytes: u64) -> Result<(usize, u64, u64), String> {
        let need = (bytes + POOL_ALIGN - 1) / POOL_ALIGN * POOL_ALIGN;
        for b in 0..self.blocks.len() {
            // the smallest free range that is big enough
            let mut best = usize::MAX;
            let mut best_len = u64::MAX;
            for k in 0..self.blocks[b].free.len() {
                let len = self.blocks[b].free[k].1;
                if len >= need && len < best_len {
                    best = k;
                    best_len = len;
                }
            }
            if best != usize::MAX {
                let (off, len) = self.blocks[b].free[best];
                if len == need {
                    self.blocks[b].free.remove(best);
                } else {
                    self.blocks[b].free[best] = (off + need, len - need);
                }
                self.pool_used += need;
                return Ok((b, off, need));
            }
        }
        // no room: a new block, and the range is its beginning
        let b = self.new_block(need.max(POOL_BLOCK_BYTES))?;
        if self.blocks[b].size > need {
            self.blocks[b].free[0] = (need, self.blocks[b].size - need);
        } else {
            self.blocks[b].free.clear();
        }
        self.pool_used += need;
        Ok((b, 0, need))
    }

    // Makes a block of `size` bytes, all of it free; returns its index.
    fn new_block(&mut self, size: u64) -> Result<usize, String> {
        let t = Instant::now();
        let usage = BUFFER_USAGE_VERTEX_BUFFER_BIT | BUFFER_USAGE_INDEX_BUFFER_BIT | BUFFER_USAGE_TRANSFER_DST_BIT;
        let mut made = None;
        if !self.staging {
            match self.direct_block(size, usage) {
                Ok(Some(x)) => made = Some(x),
                // no device-local memory the host can write (dzn has none): from here on every block is filled through the staging
                // buffer, without first allocating one that is thrown away (a few milliseconds each time)
                Ok(None) => self.staging = true,
                // without Resizable BAR the host sees only a small window of video memory (often 256 MB): when it is full, the rest
                // of the video memory is still there for staged blocks
                Err(e) => {
                    eprintln!("fangvk: no more mesh blocks in host-visible video memory ({}); new blocks go through the staging buffer", e);
                    self.staging = true;
                }
            }
        }
        let (buf, mem, ptr) = match made {
            Some(x) => x,
            None => {
                let (buf, mem, _flags) = self.create_buffer(size, usage, 0, MEMORY_PROPERTY_DEVICE_LOCAL_BIT)?;
                (buf, mem, std::ptr::null_mut())
            }
        };
        self.blocks.push(Block { buffer: buf, memory: mem, size: size, ptr: ptr, free: vec![(0, size)] });
        self.work.blocks += 1;
        self.work.block_us += t.elapsed().as_micros() as u64;
        Ok(self.blocks.len() - 1)
    }

    // A block's buffer in device-local memory that the host can write, mapped: (buffer, memory, pointer). None if the device has no
    // such memory type. On error nothing is left allocated.
    fn direct_block(&mut self, size: u64, usage: u32) -> Result<Option<(u64, u64, *mut u8)>, String> {
        let visible = MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT;
        let mut direct_bytes = size;
        for b in self.blocks.iter() {
            if !b.ptr.is_null() {
                direct_bytes += b.size;
            }
        }
        if direct_bytes > self.bar_limit {
            return Err("over FANG_VK_BAR_MB".to_string());
        }
        let (buf, mem, flags) = self.create_buffer(size, usage, 0, MEMORY_PROPERTY_DEVICE_LOCAL_BIT | visible)?;
        if flags & visible != visible {
            self.destroy_buffer(buf, mem);
            return Ok(None);
        }
        match self.map(mem) {
            Ok(p) => Ok(Some((buf, mem, p))),
            Err(e) => {
                self.destroy_buffer(buf, mem);
                Err(e)
            }
        }
    }

    // Gives a range back to its block's free list, merged with the ranges that touch it.
    fn pool_free(&mut self, block: usize, offset: u64, bytes: u64) {
        if block >= self.blocks.len() {
            return;
        }
        self.pool_used = sub_u64(self.pool_used, bytes);
        let free = &mut self.blocks[block].free;
        let mut at = free.len();
        for k in 0..free.len() {
            if free[k].0 > offset {
                at = k;
                break;
            }
        }
        free.insert(at, (offset, bytes));
        // merge with the next range, then with the previous one
        if at + 1 < free.len() && free[at].0 + free[at].1 == free[at + 1].0 {
            free[at].1 += free[at + 1].1;
            free.remove(at + 1);
        }
        if at > 0 && free[at - 1].0 + free[at - 1].1 == free[at].0 {
            free[at - 1].1 += free[at].1;
            free.remove(at);
        }
    }

    // The mesh pool: (blocks, bytes reserved from the driver, bytes in use by meshes).
    pub fn pool_stats(&self) -> (usize, u64, u64) {
        let mut total = 0u64;
        for b in self.blocks.iter() {
            total += b.size;
        }
        (self.blocks.len(), total, self.pool_used)
    }

    // Queues a copy of `bytes` bytes from `src` to a device-local block through the current staging buffer.
    fn stage(&mut self, src: *const u8, bytes: usize, block: usize, offset: u64) -> Result<(), String> {
        let visible = MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT;
        let cur = self.staging_cur;
        if self.staging_in_flight[cur] {
            for s in 0..FRAMES {
                if self.staging_slot_for_frame[s] == Some(cur) {
                    self.wait_slot(s)?;
                    break;
                }
            }
        }
        if self.staging_buf[cur] != 0 && bytes > self.staging_size[cur] {
            // a mesh bigger than the staging buffer: send what is queued, settle the GPU, and make a staging buffer that fits
            self.flush_uploads()?;
            self.settle()?;
            let (b, m) = (self.staging_buf[cur], self.staging_mem[cur]);
            self.destroy_buffer(b, m);
            self.staging_buf[cur] = 0;
            self.staging_mem[cur] = 0;
            self.staging_ptr[cur] = std::ptr::null_mut();
            self.staging_size[cur] = 0;
        }
        if self.staging_buf[cur] == 0 {
            let size = STAGING_BYTES.max((bytes + 0xfffff) & !0xfffff);
            let (b, m, _f) = self.create_buffer(size as u64, BUFFER_USAGE_TRANSFER_SRC_BIT, visible, 0)?;
            let p = match self.map(m) {
                Ok(p) => p,
                Err(e) => {
                    self.destroy_buffer(b, m);
                    return Err(e);
                }
            };
            self.staging_buf[cur] = b;
            self.staging_mem[cur] = m;
            self.staging_ptr[cur] = p;
            self.staging_size[cur] = size;
            self.staging_used = 0;
        }
        if self.staging_used + bytes > self.staging_size[cur] {
            self.flush_uploads()?;
        }
        // SAFETY: the staging buffer is mapped whole, [used, used + bytes) is inside it, and `src` has `bytes` bytes
        unsafe { std::ptr::copy_nonoverlapping(src, self.staging_ptr[cur].add(self.staging_used), bytes) };
        self.copies.push(StagedCopy { dst: self.blocks[block].buffer, dst_offset: offset, src_offset: self.staging_used as u64, size: bytes as u64 });
        self.staging_used = (self.staging_used + bytes + (POOL_ALIGN as usize) - 1) / (POOL_ALIGN as usize) * (POOL_ALIGN as usize);
        if self.in_frame {
            // a frame is being recorded and may draw this mesh: it has to be there already
            self.flush_uploads()?;
        }
        Ok(())
    }

    // Records all queued staging copies and a transfer-to-vertex barrier into `cmd`.
    fn record_copies(&self, cmd: VkCommandBuffer, src_buf: u64) {
        let mut regions: Vec<VkBufferCopy> = Vec::new();
        let mut k = 0;
        while k < self.copies.len() {
            // the copies to one block go in one command
            let dst = self.copies[k].dst;
            regions.clear();
            while k < self.copies.len() && self.copies[k].dst == dst {
                regions.push(VkBufferCopy { src_offset: self.copies[k].src_offset, dst_offset: self.copies[k].dst_offset, size: self.copies[k].size });
                k += 1;
            }
            // SAFETY: every region is inside the staging buffer and inside the destination block, both with the transfer usages
            unsafe { vkCmdCopyBuffer(cmd, src_buf, dst, regions.len() as u32, regions.as_ptr()) };
        }
        // make the writes visible to the vertex and index fetches of subsequent commands (shadow pass and main pass)
        compute::barrier(cmd, PIPELINE_STAGE_TRANSFER_BIT, PIPELINE_STAGE_VERTEX_INPUT_BIT, ACCESS_TRANSFER_WRITE_BIT, ACCESS_VERTEX_ATTRIBUTE_READ_BIT | ACCESS_INDEX_READ_BIT);
    }

    // Records queued staging copies into xfer_cmd[frame_slot] without waiting, to be submitted ahead of shadows and the frame command buffer
    // under fence[frame_slot]. Flips the ping-pong staging slot on native targets (WebGPU has no GPU wait so keeps slot 0).
    fn record_staged_uploads(&mut self) -> Result<VkCommandBuffer, String> {
        if self.copies.is_empty() {
            return Ok(0);
        }
        let slot = self.frame_slot;
        let xfer = self.xfer_cmd[slot];
        let begin = VkCommandBufferBeginInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, p_next: null(), flags: COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, p_inheritance_info: null() };
        // SAFETY: xfer_cmd[slot] is idle (this slot's fence was waited in begin_frame, and any mid-frame flush waited xfer_fence)
        let r = unsafe { vkBeginCommandBuffer(xfer, &begin) };
        vk("vkBeginCommandBuffer", r)?;
        let cur = self.staging_cur;
        self.record_copies(xfer, self.staging_buf[cur]);
        // SAFETY: the command buffer is recording
        let r = unsafe { vkEndCommandBuffer(xfer) };
        vk("vkEndCommandBuffer", r)?;
        self.copies.clear();
        self.staging_used = 0;
        if !cfg!(target_arch = "wasm32") {
            self.staging_slot_for_frame[slot] = Some(cur);
            self.staging_in_flight[cur] = true;
            self.staging_cur = 1 - cur;
        }
        Ok(xfer)
    }

    // Fallback: sends the queued staging copies to the queue (one submission) and waits for them. Nothing queued: nothing happens.
    fn flush_uploads(&mut self) -> Result<(), String> {
        if self.copies.is_empty() {
            return Ok(());
        }
        // xfer_cmd may still belong to a previous frame's submitted batch until settled
        self.settle()?;
        let t = Instant::now();
        let xfer = self.xfer_cmd[self.frame_slot];
        let begin = VkCommandBufferBeginInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, p_next: null(), flags: COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, p_inheritance_info: null() };
        // SAFETY: the transfer command buffer is idle (settled above; every flush waits for xfer_fence)
        let r = unsafe { vkBeginCommandBuffer(xfer, &begin) };
        vk("vkBeginCommandBuffer", r)?;
        let cur = self.staging_cur;
        self.record_copies(xfer, self.staging_buf[cur]);
        // SAFETY: the command buffer is recording
        let r = unsafe { vkEndCommandBuffer(xfer) };
        vk("vkEndCommandBuffer", r)?;
        let cmds: [VkCommandBuffer; 1] = [xfer];
        let submit = VkSubmitInfo {
            s_type: STRUCTURE_TYPE_SUBMIT_INFO,
            p_next: null(),
            wait_semaphore_count: 0,
            p_wait_semaphores: null(),
            p_wait_dst_stage_mask: null(),
            command_buffer_count: 1,
            p_command_buffers: cmds.as_ptr(),
            signal_semaphore_count: 0,
            p_signal_semaphores: null(),
        };
        // SAFETY: the submit info points at live locals; the fence is unsignaled
        let r = unsafe { vkQueueSubmit(self.queue, 1, &submit, self.xfer_fence) };
        vk("vkQueueSubmit", r)?;
        self.copies.clear();
        self.staging_used = 0;
        let waited = self.wait_fence(self.xfer_fence);
        self.work.flush_us += t.elapsed().as_micros() as u64;
        waited
    }

    fn wait_fence(&mut self, fence: u64) -> Result<(), String> {
        let fences: [u64; 1] = [fence];
        // SAFETY: the fence belongs to this device and was submitted
        let r = unsafe { vkWaitForFences(self.device, 1, fences.as_ptr(), TRUE, u64::MAX) };
        vk("vkWaitForFences", r)?;
        // SAFETY: the fence is signaled and no submission uses it
        let r = unsafe { vkResetFences(self.device, 1, fences.as_ptr()) };
        vk("vkResetFences", r)
    }

    // A mesh's bounding sphere: its middle, in the mesh's own coordinates, and its radius.
    pub fn mesh_sphere(&self, id: MeshId) -> (Vec3, f32) {
        (self.meshes[id].center, self.meshes[id].radius)
    }

    // Gives a mesh's range back to the pool. Safe to call between frames only (not between begin_frame and end_frame).
    pub fn release_mesh(&mut self, id: MeshId) {
        if id >= self.meshes.len() || !self.meshes[id].live {
            return;
        }
        let block = self.meshes[id].block;
        let offset = self.meshes[id].offset;
        let bytes = self.meshes[id].bytes;
        self.meshes[id].live = false;
        self.meshes[id].buffer = 0;
        self.meshes[id].bytes = 0;
        self.meshes[id].vertices = 0;
        self.meshes[id].glass_vertices = 0;
        self.meshes[id].indices = 0;
        self.free_slots.push(id);
        if bytes == 0 {
            return;
        }
        if self.in_frame {
            self.pending_free[self.frame_slot].push((block, offset, bytes));
        } else if self.active_frames() == FRAMES && self.submitted[1 - self.frame_slot] {
            // The frame most recently submitted may still reference this mesh; free it once that slot's fence completes.
            self.pending_free[1 - self.frame_slot].push((block, offset, bytes));
        } else if self.submitted[self.frame_slot] {
            self.pending_free[self.frame_slot].push((block, offset, bytes));
        } else {
            self.pool_free(block, offset, bytes);
        }
    }

    // The number of meshes that are uploaded and not yet released.
    pub fn mesh_count(&self) -> usize {
        self.meshes.len() - self.free_slots.len()
    }

    // ---- frames ----------------------------------------------------------------------------------------------------

    // Starts a frame: sets up the camera and the scene's look and draws the sky.
    pub fn begin_frame(&mut self, camera: &Camera, env: &Environment) -> Result<(), String> {
        if self.in_frame {
            return Err("begin_frame called twice without end_frame".to_string());
        }
        self.look_ready()?;
        self.sync_window()?;
        let slot = self.frame_slot;
        self.sync_slot_mirrors();
        // windowed frames are not waited for when they are submitted: this slot's command buffer, its staging slot,
        // its dynamic vertex buffer and any mesh released for it are free again only now
        let waited_us = self.wait_slot(slot)?;
        if self.dyn_size[slot] < self.dyn_target.min(DYNAMIC_MAX_BYTES) {
            self.grow_dynamic_slot(slot)?;
        }
        self.marks.set_slot(slot);
        self.marks.read(self.device);
        let aspect = (self.width as f32) / (self.height as f32);
        let view = camera.view_matrix();
        let proj = camera.projection(aspect);
        let vp = proj.mul(&view);
        let l = env.light_dir.normalized();
        // the tree pass's matrix: vp with the depth row written out as the reversed depth itself, z = n (f - w) / (f - n) with w the clip
        // w (the distance in front of the eye), so that z / w = n (f - d) / ((f - n) d) is what the far pass computes for the same point.
        // The scenery's vertex shader gets there as (w - z) / 2, a difference of two large numbers that loses its precision at
        // kilometres; this one keeps it.
        let near = camera.near;
        let far = camera.far;
        let k0 = near * far / (far - near);
        let k1 = near / (far - near);
        for c in 0..4 {
            self.tree_vp[c * 4] = vp.m[c * 4];
            self.tree_vp[c * 4 + 1] = vp.m[c * 4 + 1];
            self.tree_vp[c * 4 + 2] = -k1 * vp.m[c * 4 + 3] + if c == 3 { k0 } else { 0.0 };
            self.tree_vp[c * 4 + 3] = vp.m[c * 4 + 3];
        }
        // push constants of the scenery pass: vp, (offset, fog start), (camera, fog end), (light, ambient), fog colour
        for i in 0..16 {
            self.frame_pc[i] = vp.m[i];
        }
        self.frame_pc[19] = env.fog_start;
        self.frame_pc[20] = camera.position.x;
        self.frame_pc[21] = camera.position.y;
        self.frame_pc[22] = camera.position.z;
        self.frame_pc[23] = env.fog_end;
        self.frame_pc[24] = l.x;
        self.frame_pc[25] = l.y;
        self.frame_pc[26] = l.z;
        self.frame_pc[27] = env.ambient;
        self.frame_pc[28] = (env.fog_color.r as f32) / 255.0;
        self.frame_pc[29] = (env.fog_color.g as f32) / 255.0;
        self.frame_pc[30] = (env.fog_color.b as f32) / 255.0;
        self.frame_pc[31] = 0.0;
        // frustum planes (Gribb and Hartmann) from the rows of vp; m is column major
        let part = if self.square > 0.0 { [(self.square / aspect).min(1.0), self.square.min(1.0), 1.0] } else { [1.0; 3] };
        for k in 0..6 {
            let row = k / 2;
            let sign: f32 = if k % 2 == 0 { 1.0 } else { -1.0 };
            let mut p = [0.0f32; 4];
            for c in 0..4 {
                p[c] = vp.m[c * 4 + 3] + sign * vp.m[c * 4 + row] / part[row];
            }
            let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            if len > 1.0e-12 {
                for c in 0..4 {
                    p[c] /= len;
                }
            }
            self.planes[k] = p;
        }
        // the sky's own constants
        let tan_y = 1.0 / proj.m[5];
        let tan_x = tan_y * aspect;
        let fwd = camera.forward();
        let right = camera.right();
        let up = camera.up();
        let mut sky = [0.0f32; 24];
        sky[0] = (env.sky_top.r as f32) / 255.0;
        sky[1] = (env.sky_top.g as f32) / 255.0;
        sky[2] = (env.sky_top.b as f32) / 255.0;
        sky[4] = self.frame_pc[28];
        sky[5] = self.frame_pc[29];
        sky[6] = self.frame_pc[30];
        sky[8] = fwd.x;
        sky[9] = fwd.y;
        sky[10] = fwd.z;
        sky[11] = tan_x;
        sky[12] = right.x;
        sky[13] = right.y;
        sky[14] = right.z;
        sky[15] = tan_y;
        sky[16] = up.x;
        sky[17] = up.y;
        sky[18] = up.z;
        sky[20] = l.x;
        sky[21] = l.y;
        sky[22] = l.z;
        sky[23] = env.sun_glow;
        let mut pipe_sky = self.pipe_sky;
        if self.look.on {
            pipe_sky = self.look_sky_pipe();
            let eye = self.look_eye();
            sky[3] = eye[0];
            sky[7] = eye[2];
            sky[19] = eye[1];
            self.look_begin(camera, l);
        }
        self.cloud.mode = if !self.look.on { 0 } else if self.look_day_on() { clouds::TIMED } else { clouds::LOOK };
        let eye = camera.position;
        self.cloud.look([fwd.x, fwd.y, fwd.z], [right.x, right.y, right.z], [up.x, up.y, up.z], [tan_x, tan_y], [eye.x, eye.y, eye.z], near, far,
            [l.x, l.y, l.z], clouds::SUN_COLOUR, env.ambient, [sky[4], sky[5], sky[6]], env.fog_start, env.fog_end, [sky[0], sky[1], sky[2]], self.samples);

        if self.far_dirty[slot] {
            self.write_far_set(slot);
        }
        let begin = VkCommandBufferBeginInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, p_next: null(), flags: COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, p_inheritance_info: null() };
        // SAFETY: the command buffer is idle: this slot's last frame waited for its fence
        let r = unsafe { vkBeginCommandBuffer(self.cmd, &begin) };
        vk("vkBeginCommandBuffer", r)?;
        self.in_frame = true;
        self.marks.reset(self.cmd, marks::BEGIN, marks::POST + 1);
        self.marks.mark(self.cmd, marks::BEGIN);
        self.record_rows();
        self.record_trample();
        self.record_snow();
        // the queued compute dispatches go before the render pass (nothing queued: nothing recorded)
        self.compute.record(self.cmd);
        if self.cloud.on {
            self.cloud.record_low(self.cmd, slot); // a render pass of its own
        }
        let clears: [VkClearValue; 3] = [
            VkClearValue { v: [self.frame_pc[28], self.frame_pc[29], self.frame_pc[30], 1.0] },
            VkClearValue { v: [0.0, 0.0, 0.0, 0.0] },
            VkClearValue { v: [0.0, 0.0, 0.0, 0.0] },
        ];
        self.marks.mark(self.cmd, marks::PREPARE);
        // with the look on the scene goes into a pass of its own, which the post passes read (post.rs)
        let (scene_pass, scene_target) = self.post_begin(camera, l, tan_x, tan_y);
        let rp = VkRenderPassBeginInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
            p_next: null(),
            render_pass: scene_pass,
            framebuffer: scene_target,
            render_area: VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: self.scene_w as u32, height: self.scene_h as u32 } },
            clear_value_count: 2,
            p_clear_values: clears.as_ptr(),
        };
        // SAFETY: the command buffer is recording; the clear values (colour, then depth) match the attachments
        unsafe { vkCmdBeginRenderPass(self.cmd, &rp, SUBPASS_CONTENTS_INLINE) };
        let viewport = VkViewport { x: 0.0, y: 0.0, width: self.scene_w as f32, height: self.scene_h as f32, min_depth: 0.0, max_depth: 1.0 };
        let scissor = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: self.scene_w as u32, height: self.scene_h as u32 } };
        // SAFETY: recording; every pipeline has viewport and scissor as dynamic state, and they hold for the rest of the pass
        unsafe {
            vkCmdSetViewport(self.cmd, 0, 1, &viewport);
            vkCmdSetScissor(self.cmd, 0, 1, &scissor);
        }
        self.look_set_bound = false;
        if self.look.on {
            self.look_bind_set(); // its sky reads its blocks
        }
        if !self.skip_sky {
            // SAFETY: recording; the pipeline belongs to this render pass; the constants are SKY_PUSH_BYTES long
            unsafe {
                vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, pipe_sky);
                vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, SKY_PUSH_BYTES, sky.as_ptr() as *const u8);
                vkCmdDraw(self.cmd, 3, 1, 0, 0);
            }
        }
        if !self.look.on {
            // SAFETY: recording; the pipeline belongs to this render pass
            unsafe { vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.pipe_world) };
        }
        self.dyn_cursor = 0;
        self.wires.clear();
        self.horde_inst_used = 0;
        self.swarm_used = 0;
        self.grove.used = 0;
        self.puffs.used = 0;
        self.puffs.veils = false;
        // (with the look on, the first draw binds its own pipeline and set)
        self.bound_pipe = if self.look.on { u32::MAX } else { BOUND_WORLD };
        self.bound_vb_block = usize::MAX;
        self.dynamic_overflow = false;
        self.far_drawn = false;
        self.stats = Stats { triangles: 0, draws: 0, culled: 0, submit_us: 0, wait_us: 0, readback_us: 0, acquire_us: 0, present_us: 0 };
        self.stats.wait_us = waited_us;
        Ok(())
    }

    // Frees the meshes that were released while slot `slot` might draw them.
    fn free_pending(&mut self, slot: usize) {
        let pending: Vec<(usize, u64, u64)> = std::mem::take(&mut self.pending_free[slot]);
        for (b, o, n) in pending {
            self.pool_free(b, o, n);
        }
    }

    fn free_pending_all(&mut self) {
        for s in 0..FRAMES {
            self.free_pending(s);
        }
    }

    // ---- overlay (HUD) ---------------------------------------------------------------------------------------------

    // hud_triangle's, without the look.
    fn plain_triangle(&mut self, at: [[f32; 2]; 3], color: [[u8; 4]; 3]) {
        if self.hud_verts.len() + 3 > HUD_MAX_VERTICES {
            return;
        }
        let (sx, sy) = (2.0 / (self.width as f32), 2.0 / (self.height as f32));
        for i in 0..3 {
            self.hud_verts.push(HudVertex { x: at[i][0] * sx - 1.0, y: at[i][1] * sy - 1.0, color: color[i] });
        }
    }

    // Adds a solid rectangle to the overlay, drawn over the finished picture at the end of the frame. Pixel coordinates are those
    // of the frame (the top left is 0, 0), whatever the size of the window. Drawn in the order they are added.
    pub fn hud_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        if self.post.on {
            self.post_rect(x, y, w, h, c);
            return;
        }
        if w <= 0 || h <= 0 || self.hud_verts.len() + 6 > HUD_MAX_VERTICES {
            return;
        }
        let sx = 2.0 / (self.width as f32);
        let sy = 2.0 / (self.height as f32);
        let x0 = (x as f32) * sx - 1.0;
        let x1 = ((x + w) as f32) * sx - 1.0;
        let y0 = (y as f32) * sy - 1.0;
        let y1 = ((y + h) as f32) * sy - 1.0;
        let col = [c.r, c.g, c.b, 255u8];
        let a = HudVertex { x: x0, y: y0, color: col };
        let b = HudVertex { x: x1, y: y0, color: col };
        let d = HudVertex { x: x1, y: y1, color: col };
        let e = HudVertex { x: x0, y: y1, color: col };
        self.hud_verts.push(a);
        self.hud_verts.push(b);
        self.hud_verts.push(d);
        self.hud_verts.push(a);
        self.hud_verts.push(d);
        self.hud_verts.push(e);
    }

    // A rectangle that lets the picture through (alpha 0 to 1) with the look on; without it a solid one.
    pub fn hud_panel(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color, alpha: f32) {
        if self.post.on {
            self.post_panel(x, y, w, h, c, alpha);
        } else {
            self.hud_rect(x, y, w, h, c);
        }
    }

    // Adds text in fang's 5x7 font to the overlay, as the rectangles of its lit pixels: a row of a glyph is one rectangle per run
    // of lit pixels. A pixel of the font is `scale` pixels of the frame; a character advances 6 of them.
    pub fn hud_text(&mut self, x: i32, y: i32, scale: i32, c: Color, text: &str) {
        let bytes = text.as_bytes();
        for i in 0..bytes.len() {
            self.hud_glyph(x + (i as i32) * 6 * scale, y, scale, c, &font::glyph_rows(bytes[i]));
        }
    }

    // The same with small letters as small ones (letters.rs), which reach two rows lower.
    pub fn hud_text_cased(&mut self, x: i32, y: i32, scale: i32, c: Color, text: &str) {
        let bytes = text.as_bytes();
        for i in 0..bytes.len() {
            self.hud_glyph(x + (i as i32) * 6 * scale, y, scale, c, &crate::letters::rows(bytes[i]));
        }
    }

    fn hud_glyph(&mut self, x: i32, y: i32, scale: i32, c: Color, rows: &[u8]) {
        for row in 0..rows.len() {
            let bits = rows[row];
            let mut col = 0;
            while col < 5 {
                if (bits >> (4 - col)) & 1 == 0 {
                    col += 1;
                    continue;
                }
                let start = col;
                while col < 5 && (bits >> (4 - col)) & 1 != 0 {
                    col += 1;
                }
                self.hud_rect(x + (start as i32) * scale, y + (row as i32) * scale, ((col - start) as i32) * scale, scale, c);
            }
        }
    }

    // Draws the overlay inside the render pass (so it is part of the picture that is read back or presented) and empties it.
    fn record_overlay(&mut self) {
        self.cloud_pass();
        if self.hud_verts.is_empty() || !self.in_frame {
            self.hud_verts.clear();
            return;
        }
        let bytes = self.hud_verts.len() * HUD_VERTEX_BYTES;
        if !self.dyn_ensure_room(bytes) {
            self.hud_verts.clear();
            return;
        }
        // SAFETY: dyn_ptr maps at least dyn_size[slot] bytes and the range [cursor, cursor + bytes) is inside them
        unsafe { std::ptr::copy_nonoverlapping(self.hud_verts.as_ptr() as *const u8, self.dyn_ptr.add(self.dyn_cursor), bytes) };
        let offs: [u64; 1] = [self.dyn_cursor as u64];
        let bufs: [u64; 1] = [self.dyn_buf];
        // SAFETY: recording inside the render pass; the overlay pipeline belongs to it; the vertices were just written
        unsafe {
            vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.pipe_hud);
            vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, self.hud_verts.len() as u32, 1, 0, 0);
        }
        self.bound_vb_block = usize::MAX;
        self.dyn_cursor += (bytes + 15) & !15usize;
        self.hud_verts.clear();
    }

    // Is a sphere (centre in the renderer's space, as the draw offsets are) at least partly inside the view frustum?
    fn visible(&self, c: Vec3, r: f32) -> bool {
        for k in 0..6 {
            let p = self.planes[k];
            if p[0] * c.x + p[1] * c.y + p[2] * c.z + p[3] < -r {
                return false;
            }
        }
        true
    }

    // The same for a box along the axes: its middle, and half of its sides.
    pub fn box_in_view(&self, c: Vec3, half: Vec3) -> bool {
        for k in 0..6 {
            let p = self.planes[k];
            if p[0] * c.x + p[1] * c.y + p[2] * c.z + p[3] < -(p[0].abs() * half.x + p[1].abs() * half.y + p[2].abs() * half.z) {
                return false;
            }
        }
        true
    }

    fn push_frame(&mut self, offset: Vec3) {
        self.frame_pc[16] = offset.x;
        self.frame_pc[17] = offset.y;
        self.frame_pc[18] = offset.z;
        // SAFETY: recording; frame_pc is FRAME_PUSH_BYTES long
        unsafe { vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, self.frame_pc.as_ptr() as *const u8) };
    }

    // Draws an uploaded mesh translated by `offset`. Meshes outside the view are skipped here. Returns false if it was.
    pub fn draw_mesh(&mut self, id: MeshId, offset: Vec3) -> bool {
        if !self.in_frame || id >= self.meshes.len() || !self.meshes[id].live || (self.meshes[id].vertices == 0 && self.meshes[id].glass_vertices == 0) {
            return false;
        }
        let center = self.meshes[id].center + offset;
        let blk = self.meshes[id].block;
        let buf = self.meshes[id].buffer;
        let n = self.meshes[id].vertices;
        let gn = self.meshes[id].glass_vertices;
        if n > 0 {
            self.look_cast(buf, blk, self.meshes[id].offset, n, offset, center, self.meshes[id].radius);
        }
        if !self.visible(center, self.meshes[id].radius) {
            self.stats.culled += 1;
            return false;
        }
        if n > 0 {
            let first_vert = (self.meshes[id].offset / (VERTEX_BYTES as u64)) as u32;
            self.use_world_pipeline();
            self.push_frame(offset);
            if self.bound_vb_block != blk {
                let offs: [u64; 1] = [0];
                let bufs: [u64; 1] = [buf];
                // SAFETY: recording with the scenery pipeline bound; binding the 16 MiB pool block at offset 0
                unsafe { vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr()) };
                self.bound_vb_block = blk;
            }
            // SAFETY: POOL_ALIGN is a multiple of VERTEX_BYTES (20), so `first_vert` starts the mesh's `n` vertices
            unsafe { vkCmdDraw(self.cmd, n, 1, first_vert, 0) };
            self.stats.draws += 1;
            self.stats.triangles += n / 3;
        }
        if self.look.on && gn > 0 {
            let eye = Vec3::new(self.frame_pc[20], self.frame_pc[21], self.frame_pc[22]);
            let dist_sq = (self.meshes[id].glass_center + offset - eye).length_sq();
            let g_off = self.meshes[id].offset + (n as u64) * (VERTEX_BYTES as u64);
            self.look.glasses.push(look::GlassDraw { dist_sq: dist_sq, buffer: buf, offset: g_off, verts: gn, translate: offset });
        }
        true
    }

    // The bytes of the dynamic vertex buffer not yet used in this frame.
    pub fn dynamic_free(&self) -> usize {
        let cap = self.dyn_size[self.frame_slot];
        cap - self.dyn_cursor.min(cap)
    }

    // Draws vertices that exist for this frame only (they are copied into the dynamic buffer), already in the renderer's
    // space. Returns false if they did not fit (the buffer grows automatically on the next frame).
    pub fn draw_dynamic(&mut self, verts: &[Vertex]) -> bool {
        if !self.in_frame || verts.is_empty() {
            return false;
        }
        if self.look.on && verts.len() >= 3 && verts.len() % 3 == 0 && verts.chunks_exact(3).any(|tri| is_see_through_glass(&tri[0])) {
            let mut opaque = std::mem::take(&mut self.look.glass_opaque);
            let mut glass = std::mem::take(&mut self.look.glass_tmp);
            opaque.clear();
            glass.clear();
            for tri in verts.chunks_exact(3) {
                if is_see_through_glass(&tri[0]) {
                    glass.extend_from_slice(tri);
                } else {
                    opaque.extend_from_slice(tri);
                }
            }
            let op_bytes = opaque.len() * VERTEX_BYTES;
            let op_aligned = (op_bytes + 15) & !15usize;
            let gl_bytes = glass.len() * VERTEX_BYTES;
            let gl_aligned = (gl_bytes + 15) & !15usize;
            if !self.dyn_ensure_room(op_aligned + gl_aligned) {
                opaque.clear();
                glass.clear();
                self.look.glass_opaque = opaque;
                self.look.glass_tmp = glass;
                return false;
            }
            if !opaque.is_empty() {
                // SAFETY: dyn_ensure_room reserved op_aligned + gl_aligned bytes at dyn_cursor
                unsafe { std::ptr::copy_nonoverlapping(opaque.as_ptr() as *const u8, self.dyn_ptr.add(self.dyn_cursor), op_bytes) };
                let mut lo = Vec3::new(opaque[0].pos[0], opaque[0].pos[1], opaque[0].pos[2]);
                let mut hi = lo;
                for v in opaque.iter() {
                    lo = Vec3::new(lo.x.min(v.pos[0]), lo.y.min(v.pos[1]), lo.z.min(v.pos[2]));
                    hi = Vec3::new(hi.x.max(v.pos[0]), hi.y.max(v.pos[1]), hi.z.max(v.pos[2]));
                }
                let c = (lo + hi) * 0.5;
                self.look_cast(self.dyn_buf, usize::MAX, self.dyn_cursor as u64, opaque.len() as u32, Vec3::ZERO, c, (hi - c).length());
                self.use_world_pipeline();
                self.push_frame(Vec3::ZERO);
                let offs: [u64; 1] = [self.dyn_cursor as u64];
                let bufs: [u64; 1] = [self.dyn_buf];
                // SAFETY: recording with the scenery pipeline bound; the opaque vertices were just written at that offset
                unsafe {
                    vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
                    vkCmdDraw(self.cmd, opaque.len() as u32, 1, 0, 0);
                }
                self.bound_vb_block = usize::MAX;
                self.dyn_cursor += op_aligned;
                self.stats.draws += 1;
                self.stats.triangles += (opaque.len() / 3) as u32;
            }
            if !glass.is_empty() {
                let g_off = self.dyn_cursor;
                // SAFETY: dyn_ensure_room reserved room for glass right after opaque
                unsafe { std::ptr::copy_nonoverlapping(glass.as_ptr() as *const u8, self.dyn_ptr.add(g_off), gl_bytes) };
                let mut glo = Vec3::new(glass[0].pos[0], glass[0].pos[1], glass[0].pos[2]);
                let mut ghi = glo;
                for v in glass.iter() {
                    glo = Vec3::new(glo.x.min(v.pos[0]), glo.y.min(v.pos[1]), glo.z.min(v.pos[2]));
                    ghi = Vec3::new(ghi.x.max(v.pos[0]), ghi.y.max(v.pos[1]), ghi.z.max(v.pos[2]));
                }
                let eye = Vec3::new(self.frame_pc[20], self.frame_pc[21], self.frame_pc[22]);
                let dist_sq = ((glo + ghi) * 0.5 - eye).length_sq();
                self.look.glasses.push(look::GlassDraw { dist_sq: dist_sq, buffer: self.dyn_buf, offset: g_off as u64, verts: glass.len() as u32, translate: Vec3::ZERO });
                self.dyn_cursor += gl_aligned;
            }
            opaque.clear();
            glass.clear();
            self.look.glass_opaque = opaque;
            self.look.glass_tmp = glass;
            return true;
        }
        let bytes = verts.len() * VERTEX_BYTES;
        if !self.dyn_ensure_room(bytes) {
            return false;
        }
        // SAFETY: dyn_ptr maps at least dyn_size[slot] bytes and the range [cursor, cursor + bytes) is inside them
        unsafe { std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, self.dyn_ptr.add(self.dyn_cursor), bytes) };
        let (center, radius) = if self.look.on {
            let mut lo = Vec3::new(verts[0].pos[0], verts[0].pos[1], verts[0].pos[2]);
            let mut hi = lo;
            for v in verts.iter() {
                lo = Vec3::new(lo.x.min(v.pos[0]), lo.y.min(v.pos[1]), lo.z.min(v.pos[2]));
                hi = Vec3::new(hi.x.max(v.pos[0]), hi.y.max(v.pos[1]), hi.z.max(v.pos[2]));
            }
            let c = (lo + hi) * 0.5;
            (c, (hi - c).length())
        } else {
            (Vec3::ZERO, 0.0)
        };
        self.look_cast(self.dyn_buf, usize::MAX, self.dyn_cursor as u64, verts.len() as u32, Vec3::ZERO, center, radius);
        self.use_world_pipeline();
        self.push_frame(Vec3::ZERO);
        let offs: [u64; 1] = [self.dyn_cursor as u64];
        let bufs: [u64; 1] = [self.dyn_buf];
        // SAFETY: recording with the scenery pipeline bound; the vertices were just written at that offset
        unsafe {
            vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, verts.len() as u32, 1, 0, 0);
        }
        self.bound_vb_block = usize::MAX;
        self.dyn_cursor += (bytes + 15) & !15usize;
        self.stats.draws += 1;
        self.stats.triangles += (verts.len() / 3) as u32;
        true
    }

    // Like draw_dynamic, but blended over the picture: the colour is src * alpha/255 + dst * (1 - alpha/255), depth is tested and
    // not written. Draw it after everything opaque (the software renderer's draw_skinned_blend is its counterpart).
    pub fn draw_dynamic_blend(&mut self, verts: &[Vertex], alpha: u8) -> bool {
        if !self.in_frame || verts.is_empty() || alpha == 0 {
            return false;
        }
        let bytes = verts.len() * VERTEX_BYTES;
        if !self.dyn_ensure_room(bytes) {
            return false;
        }
        // SAFETY: dyn_ptr maps at least dyn_size[slot] bytes and the range [cursor, cursor + bytes) is inside them
        unsafe { std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, self.dyn_ptr.add(self.dyn_cursor), bytes) };
        self.cloud_pass();
        self.use_pipeline(BOUND_BLEND);
        self.push_frame(Vec3::ZERO);
        let c = (alpha as f32) / 255.0;
        let constants: [f32; 4] = [c, c, c, c];
        let offs: [u64; 1] = [self.dyn_cursor as u64];
        let bufs: [u64; 1] = [self.dyn_buf];
        // SAFETY: recording with the see-through pipeline bound, whose blend constants are dynamic; the vertices were just written at that offset
        unsafe {
            vkCmdSetBlendConstants(self.cmd, constants.as_ptr());
            vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, verts.len() as u32, 1, 0, 0);
        }
        self.bound_vb_block = usize::MAX;
        self.dyn_cursor += (bytes + 15) & !15usize;
        self.stats.draws += 1;
        self.stats.triangles += (verts.len() / 3) as u32;
        true
    }

    // Like draw_dynamic (alpha 255) or draw_dynamic_blend, but without the fog of the picture: for a beacon, which carries through mist as far as
    // it can be seen at all. The thin air over the distance and the depth test still hold.
    pub fn draw_beacon(&mut self, verts: &[Vertex], alpha: u8) -> bool {
        // (where the fog begins and ends: the w of offset_fog_start and of cam_fog_end in the push constants)
        let (start, end) = (self.frame_pc[19], self.frame_pc[23]);
        self.frame_pc[19] = 1.0e7;
        self.frame_pc[23] = 2.0e7;
        let drawn = if alpha == 255 { self.draw_dynamic(verts) } else { self.draw_dynamic_blend(verts, alpha) };
        self.frame_pc[19] = start;
        self.frame_pc[23] = end;
        drawn
    }

    // Makes the scenery pipeline the bound one again after instanced or see-through draws.
    fn use_world_pipeline(&mut self) {
        self.use_pipeline(BOUND_WORLD);
    }

    // Binds one of the scenery pipelines unless it is the bound one already.
    fn use_pipeline(&mut self, which: u32) {
        if self.bound_pipe != which {
            let mut pipe = self.pipe_world;
            if which == BOUND_HORDE {
                pipe = self.pipe_horde;
            } else if which == BOUND_BLEND {
                pipe = self.pipe_blend;
            } else if which == BOUND_TREES {
                pipe = self.pipe_trees;
            } else if which == BOUND_ROADS {
                pipe = self.pipe_roads;
            } else if which == BOUND_WIRES {
                pipe = self.pipe_wires;
            }
            if self.look.on {
                pipe = self.look_pipe(which);
            }
            // SAFETY: recording inside the render pass; the pipeline belongs to it
            unsafe { vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, pipe) };
            if self.look.on && !self.look_set_bound {
                self.look_bind_set();
            }
            self.bound_pipe = which;
        }
    }

    // ---- instanced meshes (a crowd) ---------------------------------------------------------------------------------

    // Reserves the memory instanced drawing uses, once and for good: `poses` regions that each hold up to `verts_per_pose`
    // vertices (a posed mesh, see horde_set_pose) and room for `instances` instances per frame, all in one persistently mapped
    // buffer. Nothing is allocated per frame. Asking again for no more than what is reserved does nothing.
    pub fn horde_reserve(&mut self, poses: usize, verts_per_pose: usize, instances: usize) -> Result<(), String> {
        self.horde_reserve_classes(&[(poses, verts_per_pose)], instances)
    }

    // The same with regions of more than one size: `(count, verts_per_pose)` for each class. The regions are numbered through the classes in
    // the order given.
    pub fn horde_reserve_classes(&mut self, classes: &[(usize, usize)], instances: usize) -> Result<(), String> {
        let mut at: Vec<usize> = Vec::new();
        let mut room: Vec<usize> = Vec::new();
        let mut pose_stride = 0;
        for c in 0..classes.len() {
            let pose_bytes = (classes[c].1 * VERTEX_BYTES + 15) & !15usize;
            for _k in 0..classes[c].0 {
                at.push(pose_stride);
                room.push(pose_bytes);
                pose_stride += pose_bytes;
            }
        }
        let poses = at.len();
        if self.horde_buf != 0 {
            let mut fits = poses <= self.horde_at.len() && instances <= self.horde_inst_cap;
            for i in 0..poses {
                fits = fits && room[i] <= self.horde_room[i];
            }
            if fits {
                return Ok(());
            }
            return Err("the instancing buffer is already reserved, with less room than asked for".to_string());
        }
        let frames = self.active_frames();
        let base = frames * pose_stride;
        let total = base + frames * instances * INSTANCE_BYTES;
        if total == 0 {
            return Ok(());
        }
        let (b, m, _f) = self.create_buffer(total as u64, BUFFER_USAGE_VERTEX_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
        self.horde_buf = b;
        self.horde_mem = m;
        self.horde_ptr = self.map(m)?;
        self.horde_at = at;
        self.horde_room = room;
        self.horde_pose_stride = if frames == FRAMES { pose_stride } else { 0 };
        self.horde_inst_base = base;
        self.horde_inst_cap = instances;
        self.horde_verts = vec![0u32; poses];
        self.horde_pose_radius = vec![0.0f32; poses];
        self.horde_pose_gen = vec![0u64; poses];
        self.horde_pose_slot_gen = [vec![0u64; poses], vec![0u64; poses]];
        self.horde_pose_cache = vec![Vec::new(); poses];
        Ok(())
    }

    // Writes the vertices of one posed mesh (flat-shaded triangles in the mesh's own space, as mesh::push_skinned makes them with
    // an identity model) into pose region `slot`, where horde_draw finds them. Call after begin_frame (the current frame slot, which
    // may be reading its buffer, has been waited for by then). False if the vertices do not fit the region.
    pub fn horde_set_pose(&mut self, slot: usize, verts: &[Vertex]) -> bool {
        let bytes = verts.len() * VERTEX_BYTES;
        if self.horde_buf == 0 || slot >= self.horde_at.len() || bytes > self.horde_room[slot] {
            return false;
        }
        let fslot = self.frame_slot;
        let mut r2: f32 = 0.0;
        if !verts.is_empty() {
            for v in verts.iter() {
                let d = v.pos[0] * v.pos[0] + v.pos[1] * v.pos[1] + v.pos[2] * v.pos[2];
                if d > r2 {
                    r2 = d;
                }
            }
            let dst = fslot * self.horde_pose_stride + self.horde_at[slot];
            // SAFETY: the region [dst, dst + bytes) is inside the mapping and `verts` has `bytes` bytes
            unsafe { std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, self.horde_ptr.add(dst), bytes) };
        }
        self.horde_verts[slot] = verts.len() as u32;
        self.horde_pose_radius[slot] = r2.sqrt();
        if self.active_frames() == FRAMES {
            let gen = self.horde_pose_gen[slot].wrapping_add(1);
            self.horde_pose_gen[slot] = gen;
            self.horde_pose_slot_gen[fslot][slot] = gen;
            let other = 1 - fslot;
            if !self.submitted[other] {
                if !verts.is_empty() {
                    let dst = other * self.horde_pose_stride + self.horde_at[slot];
                    // SAFETY: the other slot is idle and inside the mapping
                    unsafe { std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, self.horde_ptr.add(dst), bytes) };
                }
                self.horde_pose_slot_gen[other][slot] = gen;
            } else {
                // Keep a copy so the other slot picks up the updated pose once its fence finishes.
                let cache = &mut self.horde_pose_cache[slot];
                cache.resize(bytes, 0);
                if bytes > 0 {
                    // SAFETY: `verts` has `bytes` bytes and `cache` has `bytes` bytes
                    unsafe { std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, cache.as_mut_ptr(), bytes) };
                }
            }
        }
        true
    }

    // Draws pose region `slot` once for every instance in `inst`: one instanced draw call, the instances copied into the
    // instance part of the buffer. Instances outside the view should be left out by the caller (the vertex work is per instance).
    // False if nothing was drawn (no such pose, nothing to draw, or the instance space of the frame is used up).
    pub fn horde_draw(&mut self, slot: usize, inst: &[HordeInstance]) -> bool {
        self.horde_draw_as(slot, inst, BOUND_HORDE)
    }

    // horde_draw with the pipeline that reads the instances: the plain crowd's, or the look's dressed one.
    fn horde_draw_as(&mut self, slot: usize, inst: &[HordeInstance], which: u32) -> bool {
        if !self.in_frame || self.horde_buf == 0 || slot >= self.horde_at.len() || inst.is_empty() {
            return false;
        }
        let verts = self.horde_verts[slot];
        if verts == 0 {
            return false;
        }
        if self.horde_inst_used + inst.len() > self.horde_inst_cap {
            self.dynamic_overflow = true;
            return false;
        }
        let fslot = self.frame_slot;
        let pose_off = fslot * self.horde_pose_stride + self.horde_at[slot];
        if self.active_frames() == FRAMES && self.horde_pose_slot_gen[fslot][slot] != self.horde_pose_gen[slot] {
            let cache = &self.horde_pose_cache[slot];
            if !cache.is_empty() {
                // SAFETY: fence[fslot] was waited in begin_frame and `cache` fits inside the pose region
                unsafe { std::ptr::copy_nonoverlapping(cache.as_ptr(), self.horde_ptr.add(pose_off), cache.len()) };
            }
            self.horde_pose_slot_gen[fslot][slot] = self.horde_pose_gen[slot];
        }
        let inst_base = self.horde_inst_base + fslot * self.horde_inst_cap * INSTANCE_BYTES;
        let at = inst_base + self.horde_inst_used * INSTANCE_BYTES;
        // SAFETY: the instances [used, used + len) are inside this frame slot's slice of the mapped instance buffer
        unsafe { std::ptr::copy_nonoverlapping(inst.as_ptr() as *const u8, self.horde_ptr.add(at), inst.len() * INSTANCE_BYTES) };
        let bounds = if self.look.on && which != BOUND_PEOPLE {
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
            let c = (lo + hi) * 0.5;
            let pad = self.horde_pose_radius[slot] * max_s2.sqrt();
            Some((c, (hi - c).length() + pad))
        } else {
            None
        };
        self.look_cast_crowd(self.horde_buf, pose_off as u64, verts, at as u64, inst.len() as u32, which == BOUND_PEOPLE, bounds);
        self.push_frame(Vec3::ZERO);
        self.use_pipeline(which);
        let offs: [u64; 2] = [pose_off as u64, at as u64];
        let bufs: [u64; 2] = [self.horde_buf, self.horde_buf];
        // SAFETY: recording with the horde pipeline bound; binding 0 holds `verts` vertices at the pose region, binding 1 one instance
        // per drawn instance at `at`
        unsafe {
            vkCmdBindVertexBuffers(self.cmd, 0, 2, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, verts, inst.len() as u32, 0, 0);
        }
        self.bound_vb_block = usize::MAX;
        self.horde_inst_used += inst.len();
        self.stats.draws += 1;
        self.stats.triangles += (verts / 3) * (inst.len() as u32);
        true
    }

    // ---- uploaded meshes drawn many times over ----------------------------------------------------------------------

    // Draws a mesh of upload_mesh once for every instance: a pose that is shared by thousands and never changes, so it is skinned and uploaded once
    // (a swarm; no region of the horde's buffer is taken). `people`: the dressed pipeline, the mesh and the instances as people_draw takes them;
    // else as horde_draw does. `cast`: they throw shadows (with the look on). The instances go to a buffer of their own, made at the first
    // call with room for `most` a frame. False if nothing was drawn.
    pub fn swarm_draw(&mut self, id: MeshId, inst: &[HordeInstance], most: usize, people: bool, cast: bool) -> bool {
        if !self.in_frame || inst.is_empty() || id >= self.meshes.len() || !self.meshes[id].live || self.meshes[id].vertices == 0 || (people && !self.look.on) {
            return false;
        }
        if self.swarm_buf == 0 {
            let total = (FRAMES * most * INSTANCE_BYTES) as u64;
            let made = self.create_buffer(total, BUFFER_USAGE_VERTEX_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0);
            let (b, m) = match made {
                Ok((b, m, _f)) => (b, m),
                Err(_) => return false,
            };
            self.swarm_ptr = match self.map(m) {
                Ok(p) => p,
                Err(_) => return false,
            };
            self.swarm_buf = b;
            self.swarm_mem = m;
            self.swarm_cap = most;
        }
        if self.swarm_used + inst.len() > self.swarm_cap {
            self.dynamic_overflow = true;
            return false;
        }
        let at = (self.frame_slot * self.swarm_cap + self.swarm_used) * INSTANCE_BYTES;
        // SAFETY: the instances [used, used + len) are inside this frame slot's part of the mapped buffer, and begin_frame waited for the slot
        unsafe { std::ptr::copy_nonoverlapping(inst.as_ptr() as *const u8, self.swarm_ptr.add(at), inst.len() * INSTANCE_BYTES) };
        let buf = self.meshes[id].buffer;
        let off = self.meshes[id].offset;
        let verts = self.meshes[id].vertices;
        if cast {
            self.look_cast_swarm(buf, off, verts, self.swarm_buf, at as u64, inst, people);
        }
        self.push_frame(Vec3::ZERO);
        self.use_pipeline(if people { BOUND_PEOPLE } else { BOUND_HORDE });
        let offs: [u64; 2] = [off, at as u64];
        let bufs: [u64; 2] = [buf, self.swarm_buf];
        // SAFETY: recording with a pipeline of two bindings bound: binding 0 the mesh's `verts` vertices in its pool block, binding 1 one record per
        // drawn instance at `at`
        unsafe {
            vkCmdBindVertexBuffers(self.cmd, 0, 2, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, verts, inst.len() as u32, 0, 0);
        }
        self.bound_vb_block = usize::MAX;
        self.swarm_used += inst.len();
        self.stats.draws += 1;
        self.stats.triangles += (verts / 3) * (inst.len() as u32);
        true
    }

    // ---- distant trees (instanced stand-ins) ------------------------------------------------------------------------
    //
    // One small shape (trees_shape: the vertices of a tree of height 1 and crown radius 1, see shaders/tree.vert) is drawn once for every
    // tree of a batch: a batch (upload_trees) is a tile's worth of 12-byte instance records, kept in the mesh pool like a mesh (so it is
    // released with release_mesh, staged and freed by the same rules, and culled by its bounding sphere). A draw (draw_trees) places the
    // tile with an offset like draw_mesh does, so the records stay in tile coordinates and do not change when the renderer's origin moves.

    // Uploads the shape of a slot of stand-ins (0 the tree, 1 the house, 2 the road strip; once each; asking again replaces it).
    pub fn trees_shape(&mut self, slot: usize, verts: &[Vertex]) -> Result<(), String> {
        if slot > 2 {
            return Err(format!("trees_shape: no slot {}", slot));
        }
        if self.tree_mesh[slot] != usize::MAX {
            let old = self.tree_mesh[slot];
            self.release_mesh(old);
            self.tree_mesh[slot] = usize::MAX;
        }
        let (once, index) = corners_once(verts);
        let id = self.upload_shape(&once, &index)?;
        self.tree_mesh[slot] = id;
        Ok(())
    }

    // Copies a batch of tree instances into GPU memory (until release_mesh). `center` and `radius` are a bounding sphere of the trees
    // in the batch's own space (what draw_trees adds its offset to), for culling. Call between frames.
    pub fn upload_trees(&mut self, inst: &[TreeInstance], center: Vec3, radius: f32) -> Result<MeshId, String> {
        let mut slot = MeshSlot { live: true, buffer: 0, block: 0, offset: 0, bytes: 0, vertices: inst.len() as u32, glass_vertices: 0, glass_center: Vec3::ZERO, indices: 0, index_at: 0, center: center, radius: radius };
        if !inst.is_empty() {
            let bytes = inst.len() * TREE_INSTANCE_BYTES;
            let src = inst.as_ptr() as *const u8;
            let (block, offset, taken) = self.upload_bytes(src, bytes)?;
            slot.buffer = self.blocks[block].buffer;
            slot.block = block;
            slot.offset = offset;
            slot.bytes = taken;
        }
        if let Some(i) = self.free_slots.pop() {
            self.meshes[i] = slot;
            return Ok(i);
        }
        self.meshes.push(slot);
        Ok(self.meshes.len() - 1)
    }

    // Where the branching trees of the chunks give way to their stand-ins (docs/design/forest.md): the last real tree is gone at `end` from the
    // camera along the ground, the first stand-in begins to grow `wide` nearer. For the trees of the slot 0 drawn with the richer look.
    // `shift`: distances are taken from so far north of the camera (0; to measure popping).
    pub fn trees_edge(&mut self, end: f32, wide: f32, shift: f32) {
        self.tree_edge = [end, wide.max(0.01), shift];
    }

    // Draws a batch of trees: the shape once for every instance, the batch placed by `offset` (renderer units). `ring` is the number
    // tree.vert reads to leave out the trees that the chunks' own trees stand for (see worldvk). False if nothing was drawn (outside
    // the view, no shape, an empty batch).
    pub fn draw_trees(&mut self, slot: usize, id: MeshId, offset: Vec3, ring: f32) -> bool {
        self.draw_trees_part(slot, id, offset, ring, 0, u32::MAX)
    }

    // draw_trees with `count` corners of the shape's triangles from `first` on: a slot's buffer can hold several shapes (cut to what it holds).
    pub fn draw_trees_part(&mut self, slot: usize, id: MeshId, offset: Vec3, ring: f32, first: u32, count: u32) -> bool {
        if slot > 2 || !self.in_frame || self.tree_mesh[slot] == usize::MAX || id >= self.meshes.len() || !self.meshes[id].live || self.meshes[id].vertices == 0 {
            return false;
        }
        let shape = self.tree_mesh[slot];
        if !self.meshes[shape].live || self.meshes[shape].indices == 0 {
            return false;
        }
        let center = self.meshes[id].center + offset;
        if !self.visible(center, self.meshes[id].radius) {
            self.stats.culled += 1;
            return false;
        }
        self.draw_placed(slot, shape, id, offset, ring, first, count);
        true
    }

    // Draws a mesh of the scenery's kind (a landmark: tree.vert's mode 3) that stands beyond the chunks, with the distant things' depth.
    // `at` is a batch of one record (upload_trees): its first number how far the far ground is above the thing's floor, its third the floor. It throws its
    // shadow like any mesh. False if it is outside the view.
    pub fn draw_landmark(&mut self, mesh: MeshId, at: MeshId, offset: Vec3, ring: f32) -> bool {
        if !self.in_frame || mesh >= self.meshes.len() || at >= self.meshes.len() || !self.meshes[mesh].live || !self.meshes[at].live || self.meshes[mesh].vertices == 0 || self.meshes[at].vertices != 1 {
            return false;
        }
        let center = self.meshes[mesh].center + offset;
        let radius = self.meshes[mesh].radius;
        self.look_cast(self.meshes[mesh].buffer, self.meshes[mesh].block, self.meshes[mesh].offset, self.meshes[mesh].vertices, offset, center, radius);
        if !self.visible(center, radius) {
            self.stats.culled += 1;
            return false;
        }
        self.draw_placed(3, mesh, at, offset, ring, 0, u32::MAX);
        true
    }

    // The draw of both: every record of the batch `id` as the triangles of `shape` (which has indices, or none) from corner `first` on.
    fn draw_placed(&mut self, slot: usize, shape: MeshId, id: MeshId, offset: Vec3, ring: f32, first: u32, count: u32) {
        let instances = self.meshes[id].vertices;
        let corners = self.meshes[shape].vertices.max(self.meshes[shape].indices);
        let first = first.min(corners);
        let verts = count.min(corners - first);
        let pipe = if slot == 2 { BOUND_ROADS } else { BOUND_TREES };
        self.use_pipeline(pipe);
        // the scenery's push constants with the tree pass's matrix, the tile's offset and the ring number
        let mut pc = self.frame_pc;
        for i in 0..16 {
            pc[i] = self.tree_vp[i];
        }
        pc[16] = offset.x;
        pc[17] = offset.y;
        pc[18] = offset.z;
        pc[31] = ring + (slot as f32) * SHAPE_STEP; // tree.vert: the slot above the ring's 2^22
        if slot == 0 && self.look.on {
            // in the fog colour, which look.frag does not read
            pc[28] = self.tree_edge[0];
            pc[29] = self.tree_edge[1];
            pc[30] = self.tree_edge[2];
        }
        if slot == 2 {
            pc[17] = (self.scene_h as f32) * 0.5; // the road strips measure their width in pixels (their offset has no height)
        }
        // SAFETY: recording; pc is FRAME_PUSH_BYTES long
        unsafe { vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, pc.as_ptr() as *const u8) };
        let offs: [u64; 2] = [self.meshes[shape].offset, self.meshes[id].offset];
        let bufs: [u64; 2] = [self.meshes[shape].buffer, self.meshes[id].buffer];
        // SAFETY: recording with the tree pipeline bound; the shape has at least `first + verts` vertices in binding 0, or so many indices that all
        // name one of its vertices there (upload_shape), and binding 1 holds `instances` instance records
        unsafe {
            vkCmdBindVertexBuffers(self.cmd, 0, 2, bufs.as_ptr(), offs.as_ptr());
            if self.meshes[shape].indices > 0 {
                vkCmdBindIndexBuffer(self.cmd, bufs[0], self.meshes[shape].index_at, INDEX_TYPE_UINT32);
                vkCmdDrawIndexed(self.cmd, verts, instances, first, 0, 0);
            } else {
                vkCmdDraw(self.cmd, verts, instances, first, 0);
            }
        }
        self.bound_vb_block = usize::MAX;
        self.stats.draws += 1;
        self.stats.triangles += (verts / 3) * instances;
    }

    // ---- instances from a storage buffer (compute.rs) ---------------------------------------------------------------

    // Draws `vertices` vertices for each of `count` instances, starting at instance `first`, with a drawer (Compute::drawer_create)
    // whose per-instance binding is the storage buffer `buffer`. The push constants are the scenery's with the tree pass's matrix
    // (the depth row already reversed), `offset` (renderer units) where a mesh's offset would be. Nothing is drawn (false) if the
    // sphere of `radius` round `offset` is outside the view. Call inside a frame, with the opaque scenery.
    pub fn draw_instances(&mut self, drawer: usize, buffer: usize, first: u32, count: u32, vertices: u32, offset: Vec3, radius: f32) -> bool {
        if !self.in_frame || count == 0 || vertices == 0 || (self.post.hdr && !self.post.on) {
            return false;
        }
        let pipe = self.compute.drawer_pipeline(drawer);
        let (buf, bytes) = match self.compute.buffer(buffer) {
            Some(b) => b,
            None => return false,
        };
        if pipe == 0 || bytes == 0 {
            return false;
        }
        if !self.visible(offset, radius) {
            self.stats.culled += 1;
            return false;
        }
        let mut pc = self.frame_pc;
        for i in 0..16 {
            pc[i] = self.tree_vp[i];
        }
        pc[16] = offset.x;
        pc[17] = offset.y;
        pc[18] = offset.z;
        let bufs: [u64; 1] = [buf];
        let offs: [u64; 1] = [0];
        // SAFETY: recording inside the render pass; the drawer's pipeline was made for it with the scenery's layout; the caller's
        // instances lie in the buffer, which the barrier before the render pass made readable as vertex input
        unsafe {
            vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, pipe);
            vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, pc.as_ptr() as *const u8);
            vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, vertices, count, 0, first);
        }
        // some other pipeline is bound now: the next scenery draw binds its own again
        self.bound_pipe = BOUND_FAR;
        self.bound_vb_block = usize::MAX;
        self.stats.draws += 1;
        self.stats.triangles += (vertices / 3) * count;
        true
    }

    // Ends the frame: submits it, waits for the GPU and copies the finished image into `fb` (RGBA8, top row first), which
    // has to be as large as the renderer.
    pub fn end_frame(&mut self, fb: &mut Framebuffer) -> Result<(), String> {
        if !self.in_frame {
            return Err("end_frame called without begin_frame".to_string());
        }
        if fb.width != self.width || fb.height != self.height {
            return Err(format!("the framebuffer is {}x{}, the renderer {}x{}", fb.width, fb.height, self.width, self.height));
        }
        let t0 = Instant::now();
        self.finish_picture();
        self.ensure_readback()?;
        let region = VkBufferImageCopy {
            buffer_offset: 0,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: VkImageSubresourceLayers { aspect_mask: IMAGE_ASPECT_COLOR_BIT, mip_level: 0, base_array_layer: 0, layer_count: 1 },
            image_offset: VkOffset3D { x: 0, y: 0, z: 0 },
            image_extent: extent3(self.width, self.height),
        };
        // SAFETY: the render pass left the image in TRANSFER_SRC_OPTIMAL; the buffer holds width * height * 4 bytes
        unsafe { vkCmdCopyImageToBuffer(self.cmd, self.color_image, IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, self.readback_buf, 1, &region) };
        let barrier = VkBufferMemoryBarrier {
            s_type: STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER,
            p_next: null(),
            src_access_mask: ACCESS_TRANSFER_WRITE_BIT,
            dst_access_mask: ACCESS_HOST_READ_BIT,
            src_queue_family_index: QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: QUEUE_FAMILY_IGNORED,
            buffer: self.readback_buf,
            offset: 0,
            size: WHOLE_SIZE,
        };
        // SAFETY: recording; makes the copy's writes visible to the host reads after the fence
        unsafe { vkCmdPipelineBarrier(self.cmd, PIPELINE_STAGE_TRANSFER_BIT, PIPELINE_STAGE_HOST_BIT, 0, 0, std::ptr::null(), 1, &barrier, 0, std::ptr::null()) };
        // SAFETY: recording
        let r = unsafe { vkEndCommandBuffer(self.cmd) };
        self.in_frame = false;
        vk("vkEndCommandBuffer", r)?;
        // staged uploads (if any) go first so both shadows and the picture see them under one submit and one fence
        let mut cmds: [VkCommandBuffer; 3] = [0usize; 3];
        let mut cmd_count: u32 = 0;
        let xfer = self.record_staged_uploads()?;
        if xfer != 0 {
            cmds[cmd_count as usize] = xfer;
            cmd_count += 1;
        }
        let shadows = if self.look.on { self.look_record_shadows()? } else { 0 };
        if shadows != 0 {
            cmds[cmd_count as usize] = shadows;
            cmd_count += 1;
        }
        cmds[cmd_count as usize] = self.cmd;
        cmd_count += 1;
        let slot = self.frame_slot;
        let submit = VkSubmitInfo {
            s_type: STRUCTURE_TYPE_SUBMIT_INFO,
            p_next: null(),
            wait_semaphore_count: 0,
            p_wait_semaphores: null(),
            p_wait_dst_stage_mask: null(),
            command_buffer_count: cmd_count,
            p_command_buffers: cmds.as_ptr(),
            signal_semaphore_count: 0,
            p_signal_semaphores: null(),
        };
        // SAFETY: the submit info points at live locals; the fence is unsignaled
        let r = unsafe { vkQueueSubmit(self.queue, 1, &submit, self.fence[slot]) };
        vk("vkQueueSubmit", r)?;
        let t1 = Instant::now();
        self.wait_fence(self.fence[slot])?;
        if let Some(st) = self.staging_slot_for_frame[slot].take() {
            self.staging_in_flight[st] = false;
        }
        let bit = !(1u8 << (slot as u8));
        for k in 0..self.textures.len() {
            self.textures[k].rows_sent_mask &= bit;
        }
        let t2 = Instant::now();
        let n = (self.width as usize) * (self.height as usize) * 4;
        if fb.color.len() != n {
            return Err("the framebuffer has the wrong size".to_string());
        }
        // SAFETY: the readback buffer is mapped, holds n bytes, and the fence says the GPU is done with it
        // libc's memcpy reads in wide blocks, which matters where the mapping is write-combined (uncached) memory
        unsafe { memcpy(fb.color.as_mut_ptr() as *mut std::ffi::c_void, self.readback_ptr as *const std::ffi::c_void, n) };
        let t3 = Instant::now();
        self.stats.submit_us = t1.duration_since(t0).as_micros() as u64;
        self.stats.wait_us = t2.duration_since(t1).as_micros() as u64;
        self.stats.readback_us = t3.duration_since(t2).as_micros() as u64;
        // meshes released during the frame can go now
        self.free_pending(slot);
        if self.dynamic_overflow {
            return Err(format!("the dynamic vertex buffer ({} bytes) or the instance space overflowed", self.dyn_size[slot]));
        }
        Ok(())
    }

    // ---- windowed frames -------------------------------------------------------------------------------------------

    // Ends the frame like end_frame, but presents it: the finished image is blitted to the next swapchain image (scaled to fit,
    // the aspect ratio kept, black around it) and queued for display. The GPU is not waited for here but at the next begin_frame,
    // so the CPU can start on the next frame meanwhile. `capture`: if given, the finished picture (overlay included, at the
    // frame's own size) is also read back into it, which does wait for the GPU.
    pub fn end_frame_present(&mut self, capture: Option<&mut Framebuffer>) -> Result<(), String> {
        if !self.windowed {
            return Err("end_frame_present needs a renderer made with new_windowed".to_string());
        }
        if !self.in_frame {
            return Err("end_frame_present called without begin_frame".to_string());
        }
        let capturing = capture.is_some();
        if let Some(fb) = capture.as_ref() {
            if fb.width != self.width || fb.height != self.height || fb.color.len() != (self.width as usize) * (self.height as usize) * 4 {
                return Err(format!("the capture framebuffer is not {}x{}", self.width, self.height));
            }
        }
        let t0 = Instant::now();
        self.finish_picture();
        if capturing {
            self.ensure_readback()?;
            self.record_readback();
        }
        let slot = self.frame_slot;
        // the next swapchain image; a swapchain that no longer fits is rebuilt first (and again if the driver says out of date)
        let ta = Instant::now();
        let mut index: u32 = 0;
        let mut have = false;
        let mut tries = 0;
        while tries < 4 {
            tries += 1;
            if self.rebuild {
                self.create_swapchain()?;
            }
            if self.minimized {
                break;
            }
            // SAFETY: valid device, swapchain and semaphore (unsignaled: this slot's last use was waited for in begin_frame); `index` is a valid out pointer
            let r = unsafe { vkAcquireNextImageKHR(self.device, self.swapchain, u64::MAX, self.acquire_sem[slot], 0, &mut index) };
            if r == SUCCESS || r == SUBOPTIMAL_KHR {
                have = true;
                break;
            }
            if r == ERROR_OUT_OF_DATE_KHR {
                self.rebuild = true;
                continue;
            }
            vk("vkAcquireNextImageKHR", r)?;
        }
        if !have && !self.minimized {
            return Err("the swapchain stays out of date".to_string());
        }
        let acquire_us = ta.elapsed().as_micros() as u64;
        if have {
            self.record_blit(index as usize);
        }
        // SAFETY: recording
        let r = unsafe { vkEndCommandBuffer(self.cmd) };
        self.in_frame = false;
        vk("vkEndCommandBuffer", r)?;
        // staged uploads (if any) go first so both shadows and the picture see them under one submit and one fence
        let mut cmds: [VkCommandBuffer; 3] = [0usize; 3];
        let mut cmd_count: u32 = 0;
        let xfer = self.record_staged_uploads()?;
        if xfer != 0 {
            cmds[cmd_count as usize] = xfer;
            cmd_count += 1;
        }
        let shadows = if self.look.on { self.look_record_shadows()? } else { 0 };
        if shadows != 0 {
            cmds[cmd_count as usize] = shadows;
            cmd_count += 1;
        }
        cmds[cmd_count as usize] = self.cmd;
        cmd_count += 1;
        let wait_sems: [u64; 1] = [self.acquire_sem[slot]];
        let wait_stage: [u32; 1] = [PIPELINE_STAGE_TRANSFER_BIT];
        let signal_sems: [u64; 1] = [if have { self.render_sems[index as usize] } else { 0 }];
        let submit = VkSubmitInfo {
            s_type: STRUCTURE_TYPE_SUBMIT_INFO,
            p_next: null(),
            wait_semaphore_count: if have { 1 } else { 0 },
            p_wait_semaphores: wait_sems.as_ptr(),
            p_wait_dst_stage_mask: wait_stage.as_ptr(),
            command_buffer_count: cmd_count,
            p_command_buffers: cmds.as_ptr(),
            signal_semaphore_count: if have { 1 } else { 0 },
            p_signal_semaphores: signal_sems.as_ptr(),
        };
        // SAFETY: the submit info points at live locals; the fence is unsignaled
        let r = unsafe { vkQueueSubmit(self.queue, 1, &submit, self.fence[slot]) };
        vk("vkQueueSubmit", r)?;
        self.submitted[slot] = true;
        let t1 = Instant::now();
        self.stats.acquire_us = acquire_us;
        let whole_us = t1.duration_since(t0).as_micros() as u64;
        self.stats.submit_us = if whole_us > acquire_us { whole_us - acquire_us } else { 0 };
        if have {
            let chains: [u64; 1] = [self.swapchain];
            let indices: [u32; 1] = [index];
            let pinfo = VkPresentInfoKHR {
                s_type: STRUCTURE_TYPE_PRESENT_INFO_KHR,
                p_next: null(),
                wait_semaphore_count: 1,
                p_wait_semaphores: signal_sems.as_ptr(),
                swapchain_count: 1,
                p_swapchains: chains.as_ptr(),
                p_image_indices: indices.as_ptr(),
                p_results: std::ptr::null_mut(),
            };
            // SAFETY: the present info points at live locals; the image was acquired and its blit is on the queue
            let r = unsafe { vkQueuePresentKHR(self.queue, &pinfo) };
            if r == ERROR_OUT_OF_DATE_KHR {
                self.rebuild = true;
            } else if r == SUBOPTIMAL_KHR {
                if self.surface_extent_differs() {
                    self.rebuild = true;
                }
            } else {
                vk("vkQueuePresentKHR", r)?;
            }
            self.stats.present_us = t1.elapsed().as_micros() as u64;
        }
        if capturing {
            self.wait_slot(slot)?;
            let n = (self.width as usize) * (self.height as usize) * 4;
            if let Some(fb) = capture {
                // SAFETY: the readback buffer is mapped, holds n bytes, and the fence says the GPU is done with it; fb.color has n bytes
                unsafe { memcpy(fb.color.as_mut_ptr() as *mut std::ffi::c_void, self.readback_ptr as *const std::ffi::c_void, n) };
            }
        }
        let overflowed = self.dynamic_overflow;
        let last_dyn_size = self.dyn_size[slot];
        if self.active_frames() == FRAMES {
            self.frame_slot = 1 - self.frame_slot;
            self.sync_slot_mirrors();
        }
        if overflowed {
            return Err(format!("the dynamic vertex buffer ({} bytes) or the instance space overflowed", last_dyn_size));
        }
        Ok(())
    }

    // Copies the finished colour image into the readback buffer (the commands only; the caller waits for the fence).
    fn record_readback(&mut self) {
        let region = VkBufferImageCopy {
            buffer_offset: 0,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: VkImageSubresourceLayers { aspect_mask: IMAGE_ASPECT_COLOR_BIT, mip_level: 0, base_array_layer: 0, layer_count: 1 },
            image_offset: VkOffset3D { x: 0, y: 0, z: 0 },
            image_extent: extent3(self.width, self.height),
        };
        // SAFETY: the render pass left the image in TRANSFER_SRC_OPTIMAL; the buffer holds width * height * 4 bytes
        unsafe { vkCmdCopyImageToBuffer(self.cmd, self.color_image, IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, self.readback_buf, 1, &region) };
        let barrier = VkBufferMemoryBarrier {
            s_type: STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER,
            p_next: null(),
            src_access_mask: ACCESS_TRANSFER_WRITE_BIT,
            dst_access_mask: ACCESS_HOST_READ_BIT,
            src_queue_family_index: QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: QUEUE_FAMILY_IGNORED,
            buffer: self.readback_buf,
            offset: 0,
            size: WHOLE_SIZE,
        };
        // SAFETY: recording; makes the copy's writes visible to the host reads after the fence
        unsafe { vkCmdPipelineBarrier(self.cmd, PIPELINE_STAGE_TRANSFER_BIT, PIPELINE_STAGE_HOST_BIT, 0, 0, std::ptr::null(), 1, &barrier, 0, std::ptr::null()) };
    }

    // Records the copy of the finished picture to swapchain image `index`, scaled to fit with the aspect ratio kept.
    fn record_blit(&mut self, index: usize) {
        let image = self.sc_images[index];
        let sw = self.sc_extent.width as i64;
        let sh = self.sc_extent.height as i64;
        let fw = self.width as i64;
        let fh = self.height as i64;
        // the largest rectangle of the frame's shape that fits the image, centred
        let (mut dw, mut dh) = if sw * fh <= sh * fw { (sw, (fh * sw + fw / 2) / fw) } else { ((fw * sh + fh / 2) / fh, sh) };
        dw = dw.max(1).min(sw);
        dh = dh.max(1).min(sh);
        let dx = (sw - dw) / 2;
        let dy = (sh - dh) / 2;
        let range = VkImageSubresourceRange { aspect_mask: IMAGE_ASPECT_COLOR_BIT, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
        let to_dst = VkImageMemoryBarrier {
            s_type: STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            p_next: null(),
            src_access_mask: 0,
            dst_access_mask: ACCESS_TRANSFER_WRITE_BIT,
            old_layout: IMAGE_LAYOUT_UNDEFINED,
            new_layout: IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
            src_queue_family_index: QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: QUEUE_FAMILY_IGNORED,
            image: image,
            subresource_range: range,
        };
        // SAFETY: recording outside the render pass; the acquire semaphore is waited for at the transfer stage
        unsafe { vkCmdPipelineBarrier(self.cmd, PIPELINE_STAGE_TRANSFER_BIT, PIPELINE_STAGE_TRANSFER_BIT, 0, 0, std::ptr::null(), 0, std::ptr::null(), 1, &to_dst) };
        if dw < sw || dh < sh {
            let black = VkClearValue { v: [0.0, 0.0, 0.0, 1.0] };
            // SAFETY: recording; the image is in TRANSFER_DST_OPTIMAL and was created with the transfer destination usage
            unsafe { vkCmdClearColorImage(self.cmd, image, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, &black, 1, &range) };
        }
        let layers = VkImageSubresourceLayers { aspect_mask: IMAGE_ASPECT_COLOR_BIT, mip_level: 0, base_array_layer: 0, layer_count: 1 };
        let blit = VkImageBlit {
            src_subresource: layers,
            src_offsets: [VkOffset3D { x: 0, y: 0, z: 0 }, VkOffset3D { x: self.width, y: self.height, z: 1 }],
            dst_subresource: layers,
            dst_offsets: [VkOffset3D { x: dx as i32, y: dy as i32, z: 0 }, VkOffset3D { x: (dx + dw) as i32, y: (dy + dh) as i32, z: 1 }],
        };
        let same = dw == fw && dh == fh;
        let filter = if self.blit_linear && !same { FILTER_LINEAR } else { FILTER_NEAREST };
        // SAFETY: recording; the source is in TRANSFER_SRC_OPTIMAL (the render pass's final layout), the destination in TRANSFER_DST_OPTIMAL
        unsafe { vkCmdBlitImage(self.cmd, self.color_image, IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, image, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &blit, filter) };
        let to_present = VkImageMemoryBarrier {
            s_type: STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            p_next: null(),
            src_access_mask: ACCESS_TRANSFER_WRITE_BIT,
            dst_access_mask: 0,
            old_layout: IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
            new_layout: IMAGE_LAYOUT_PRESENT_SRC_KHR,
            src_queue_family_index: QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: QUEUE_FAMILY_IGNORED,
            image: image,
            subresource_range: range,
        };
        // SAFETY: recording; the semaphore signalled by the submit makes the presentation wait for all of this
        unsafe { vkCmdPipelineBarrier(self.cmd, PIPELINE_STAGE_TRANSFER_BIT, PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, 0, 0, std::ptr::null(), 0, std::ptr::null(), 1, &to_present) };
    }

    // ---- swapchain -------------------------------------------------------------------------------------------------

    fn surface_caps(&self) -> Result<VkSurfaceCapabilitiesKHR, String> {
        let mut caps = VkSurfaceCapabilitiesKHR {
            min_image_count: 0,
            max_image_count: 0,
            current_extent: VkExtent2D { width: 0, height: 0 },
            min_image_extent: VkExtent2D { width: 0, height: 0 },
            max_image_extent: VkExtent2D { width: 0, height: 0 },
            max_image_array_layers: 0,
            supported_transforms: 0,
            current_transform: 0,
            supported_composite_alpha: 0,
            supported_usage_flags: 0,
        };
        // SAFETY: valid physical device and surface; `caps` is a valid out pointer
        let r = unsafe { vkGetPhysicalDeviceSurfaceCapabilitiesKHR(self.phys, self.surface, &mut caps) };
        vk("vkGetPhysicalDeviceSurfaceCapabilitiesKHR", r)?;
        Ok(caps)
    }

    // The size the surface (the window) has now, when the driver says (an X window always has one).
    fn surface_extent(&self) -> Result<(u32, u32), String> {
        let caps = self.surface_caps()?;
        let mut w = caps.current_extent.width;
        let mut h = caps.current_extent.height;
        if w == 0xFFFFFFFF || h == 0xFFFFFFFF {
            // the surface takes the size of the swapchain: use the frame's, within the limits
            w = (self.width as u32).max(caps.min_image_extent.width).min(caps.max_image_extent.width);
            h = (self.height as u32).max(caps.min_image_extent.height).min(caps.max_image_extent.height);
        }
        Ok((w, h))
    }

    fn surface_extent_differs(&self) -> bool {
        match self.surface_extent() {
            Ok((w, h)) => w != self.sc_extent.width || h != self.sc_extent.height,
            Err(_) => true,
        }
    }

    fn create_sync(&mut self) -> Result<(), String> {
        let frames = self.active_frames();
        let info = VkSemaphoreCreateInfo { s_type: STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, p_next: null(), flags: 0 };
        for s in 0..frames {
            let mut sem: u64 = 0;
            // SAFETY: valid device and info
            let r = unsafe { vkCreateSemaphore(self.device, &info, null(), &mut sem) };
            vk("vkCreateSemaphore", r)?;
            self.acquire_sem[s] = sem;
        }
        Ok(())
    }

    // Makes the swapchain, or makes it again for the window's size now (the old one is retired and destroyed). With a window
    // that has no area there is nothing to make: `minimized` is set and `rebuild` stays, so that the next frame tries again.
    fn create_swapchain(&mut self) -> Result<(), String> {
        let caps = self.surface_caps()?;
        let (w, h) = self.surface_extent()?;
        if w == 0 || h == 0 {
            self.minimized = true;
            self.rebuild = true;
            return Ok(());
        }
        // the format: 8-bit UNORM, so that the blit copies the colour channels as they are
        let mut n: u32 = 0;
        // SAFETY: valid physical device and surface; a null array asks only for the count
        let r = unsafe { vkGetPhysicalDeviceSurfaceFormatsKHR(self.phys, self.surface, &mut n, std::ptr::null_mut()) };
        vk("vkGetPhysicalDeviceSurfaceFormatsKHR", r)?;
        let mut formats: Vec<VkSurfaceFormatKHR> = vec![VkSurfaceFormatKHR { format: 0, color_space: 0 }; n as usize];
        // SAFETY: `formats` has room for `n` entries
        let r = unsafe { vkGetPhysicalDeviceSurfaceFormatsKHR(self.phys, self.surface, &mut n, formats.as_mut_ptr()) };
        if r != SUCCESS && r != INCOMPLETE {
            vk("vkGetPhysicalDeviceSurfaceFormatsKHR", r)?;
        }
        let mut format = 0u32;
        for want in [FORMAT_B8G8R8A8_UNORM, FORMAT_R8G8B8A8_UNORM] {
            for i in 0..(n as usize).min(formats.len()) {
                if format == 0 && formats[i].format == want && formats[i].color_space == COLOR_SPACE_SRGB_NONLINEAR_KHR {
                    format = want;
                }
            }
        }
        if format == 0 {
            return Err("the window surface offers neither B8G8R8A8_UNORM nor R8G8B8A8_UNORM".to_string());
        }
        if caps.supported_usage_flags & IMAGE_USAGE_TRANSFER_DST_BIT == 0 {
            return Err("swapchain images cannot be written by a transfer on this surface".to_string());
        }
        // the blit needs the formats to allow it; linear filtering is used when the source supports it
        let mut fsrc = VkFormatProperties { linear_tiling_features: 0, optimal_tiling_features: 0, buffer_features: 0 };
        let mut fdst = fsrc;
        // SAFETY: valid physical device and out pointers
        unsafe {
            vkGetPhysicalDeviceFormatProperties(self.phys, FORMAT_R8G8B8A8_UNORM, &mut fsrc);
            vkGetPhysicalDeviceFormatProperties(self.phys, format, &mut fdst);
        }
        if fsrc.optimal_tiling_features & FORMAT_FEATURE_BLIT_SRC_BIT == 0 || fdst.optimal_tiling_features & FORMAT_FEATURE_BLIT_DST_BIT == 0 {
            return Err("this device cannot blit the frame to the swapchain format".to_string());
        }
        self.blit_linear = fsrc.optimal_tiling_features & FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT != 0;
        // the present mode: FIFO always exists; without vsync an immediate (or else mailbox) mode if there is one
        let mut pm: u32 = 0;
        // SAFETY: valid physical device and surface; a null array asks only for the count
        let r = unsafe { vkGetPhysicalDeviceSurfacePresentModesKHR(self.phys, self.surface, &mut pm, std::ptr::null_mut()) };
        vk("vkGetPhysicalDeviceSurfacePresentModesKHR", r)?;
        let mut modes: Vec<u32> = vec![0u32; pm as usize];
        // SAFETY: `modes` has room for `pm` entries
        let r = unsafe { vkGetPhysicalDeviceSurfacePresentModesKHR(self.phys, self.surface, &mut pm, modes.as_mut_ptr()) };
        if r != SUCCESS && r != INCOMPLETE {
            vk("vkGetPhysicalDeviceSurfacePresentModesKHR", r)?;
        }
        let mut has_fifo = false;
        let mut has_immediate = false;
        let mut has_mailbox = false;
        for i in 0..modes.len() {
            if modes[i] == PRESENT_MODE_FIFO_KHR {
                has_fifo = true;
            }
            if modes[i] == PRESENT_MODE_IMMEDIATE_KHR {
                has_immediate = true;
            }
            if modes[i] == PRESENT_MODE_MAILBOX_KHR {
                has_mailbox = true;
            }
        }
        let mut mode = PRESENT_MODE_FIFO_KHR;
        self.present_fallback = false;
        if !self.vsync {
            if has_immediate {
                mode = PRESENT_MODE_IMMEDIATE_KHR;
            } else if has_mailbox {
                mode = PRESENT_MODE_MAILBOX_KHR;
            } else {
                self.present_fallback = true;
            }
        }
        if !has_fifo && mode == PRESENT_MODE_FIFO_KHR {
            return Err("the window surface offers no FIFO present mode".to_string());
        }
        let mut count = caps.min_image_count + 1;
        if caps.max_image_count > 0 && count > caps.max_image_count {
            count = caps.max_image_count;
        }
        // opaque if the surface allows it, else the first mode it does
        let mut alpha = COMPOSITE_ALPHA_OPAQUE_BIT_KHR;
        if caps.supported_composite_alpha & alpha == 0 {
            alpha = caps.supported_composite_alpha & caps.supported_composite_alpha.wrapping_neg();
        }
        let old = self.swapchain;
        let info = VkSwapchainCreateInfoKHR {
            s_type: STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR,
            p_next: null(),
            flags: 0,
            surface: self.surface,
            min_image_count: count,
            image_format: format,
            image_color_space: COLOR_SPACE_SRGB_NONLINEAR_KHR,
            image_extent: VkExtent2D { width: w, height: h },
            image_array_layers: 1,
            image_usage: IMAGE_USAGE_TRANSFER_DST_BIT,
            image_sharing_mode: SHARING_MODE_EXCLUSIVE,
            queue_family_index_count: 0,
            p_queue_family_indices: null(),
            pre_transform: caps.current_transform,
            composite_alpha: alpha,
            present_mode: mode,
            clipped: TRUE,
            old_swapchain: old,
        };
        // everything that uses the old swapchain (and its semaphores) has to be over
        // SAFETY: valid device
        unsafe { vkDeviceWaitIdle(self.device) };
        self.settle()?;
        let mut sc: u64 = 0;
        // SAFETY: `info` and what it points to outlive the call; the old swapchain is retired by it
        let r = unsafe { vkCreateSwapchainKHR(self.device, &info, null(), &mut sc) };
        vk("vkCreateSwapchainKHR", r)?;
        if old != 0 {
            // SAFETY: the device is idle and the old swapchain was retired by the call above
            unsafe { vkDestroySwapchainKHR(self.device, old, null()) };
        }
        self.swapchain = sc;
        self.sc_format = format;
        self.sc_extent = VkExtent2D { width: w, height: h };
        self.present_mode = mode;
        let mut ni: u32 = 0;
        // SAFETY: valid device and swapchain; a null array asks only for the count
        let r = unsafe { vkGetSwapchainImagesKHR(self.device, sc, &mut ni, std::ptr::null_mut()) };
        vk("vkGetSwapchainImagesKHR", r)?;
        let mut images: Vec<u64> = vec![0u64; ni as usize];
        // SAFETY: `images` has room for `ni` handles
        let r = unsafe { vkGetSwapchainImagesKHR(self.device, sc, &mut ni, images.as_mut_ptr()) };
        if r != SUCCESS && r != INCOMPLETE {
            vk("vkGetSwapchainImagesKHR", r)?;
        }
        self.sc_images = images;
        // one render-finished semaphore per image: the presentation of an image has finished with it by the time it is acquired again
        self.destroy_render_sems();
        let sinfo = VkSemaphoreCreateInfo { s_type: STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, p_next: null(), flags: 0 };
        for _i in 0..self.sc_images.len() {
            let mut sem: u64 = 0;
            // SAFETY: valid device and info
            let r = unsafe { vkCreateSemaphore(self.device, &sinfo, null(), &mut sem) };
            if r != SUCCESS {
                vk("vkCreateSemaphore", r)?;
            }
            self.render_sems.push(sem);
        }
        if old != 0 {
            self.recreations += 1;
        }
        self.minimized = false;
        self.rebuild = false;
        Ok(())
    }

    fn destroy_render_sems(&mut self) {
        let sems: Vec<u64> = std::mem::take(&mut self.render_sems);
        for sem in sems {
            // SAFETY: the device is idle (callers wait) and `sem` was made from it
            unsafe { vkDestroySemaphore(self.device, sem, null()) };
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        if self.device != 0 {
            // SAFETY: valid device; nothing can still be using what is destroyed below once the queue is idle
            unsafe { vkDeviceWaitIdle(self.device) };
            self.free_pending_all();
            self.marks.destroy(self.device);
            self.save_and_destroy_pipeline_cache();
            self.destroy_post();
            self.destroy_look();
            self.destroy_grove();
            self.destroy_puffs();
            self.destroy_sprites();
            self.compute.destroy();
            let blocks: Vec<Block> = std::mem::take(&mut self.blocks);
            for b in blocks.iter() {
                self.destroy_buffer(b.buffer, b.memory);
            }
            for i in 0..2 {
                let (b, m) = (self.staging_buf[i], self.staging_mem[i]);
                self.destroy_buffer(b, m);
            }
            for i in 0..FRAMES {
                let (b, m) = (self.dyn_bufs[i], self.dyn_mems[i]);
                self.destroy_buffer(b, m);
            }
            let (b, m) = (self.horde_buf, self.horde_mem);
            self.destroy_buffer(b, m);
            let (b, m) = (self.swarm_buf, self.swarm_mem);
            self.destroy_buffer(b, m);
            for i in 0..FRAMES {
                let (b, m) = (self.far_buf[i], self.far_mem[i]);
                self.destroy_buffer(b, m);
            }
            for i in 0..2 {
                let (b, m) = (self.cloud.ubo[i], self.cloud.ubo_mem[i]);
                self.destroy_buffer(b, m);
            }
            self.destroy_cloud_target();
            self.cloud.destroy(self.device);
            let (i, m, v) = (self.cloud.shade_image, self.cloud.shade_mem, self.cloud.shade_view);
            // SAFETY: the handles are 0 (a no-op) or were made from this device, which is idle
            unsafe {
                vkDestroyImageView(self.device, v, null());
                vkDestroyImage(self.device, i, null());
            }
            self.free_memory(m);
            for i in 0..self.textures.len() {
                if self.textures[i].live {
                    self.destroy_texture_image(i);
                }
            }
            let (b, m) = (self.readback_buf, self.readback_mem);
            self.destroy_buffer(b, m);
            self.destroy_render_sems();
            let d = self.device;
            for i in 0..FRAMES {
                if self.acquire_sem[i] != 0 {
                    // SAFETY: made from this device; the queue is idle
                    unsafe { vkDestroySemaphore(d, self.acquire_sem[i], null()) };
                }
            }
            if self.swapchain != 0 {
                // a swapchain exists only if the device was made with VK_KHR_swapchain (its function is not loaded otherwise)
                // SAFETY: made from this device; the queue is idle
                unsafe { vkDestroySwapchainKHR(d, self.swapchain, null()) };
            }
            // SAFETY (each call below): the handle is either 0 (a no-op) or was created from this device and is idle
            unsafe {
                vkDestroyPipeline(d, self.pipe_world, null());
                vkDestroyPipeline(d, self.pipe_sky, null());
                vkDestroyPipeline(d, self.pipe_hud, null());
                vkDestroyPipeline(d, self.pipe_horde, null());
                vkDestroyPipeline(d, self.pipe_blend, null());
                vkDestroyPipeline(d, self.pipe_trees, null());
                vkDestroyPipeline(d, self.pipe_roads, null());
                vkDestroyPipeline(d, self.pipe_wires, null());
                vkDestroyPipeline(d, self.pipe_far, null());
                vkDestroyPipelineLayout(d, self.far_layout, null());
                vkDestroyDescriptorPool(d, self.desc_pool, null());
                vkDestroyDescriptorSetLayout(d, self.set_layout, null());
                vkDestroySampler(d, self.sampler, null());
                vkDestroyPipelineLayout(d, self.layout, null());
                for i in 0..MODULES {
                    vkDestroyShaderModule(d, self.modules[i], null());
                }
                vkDestroyFramebuffer(d, self.framebuffer, null());
                vkDestroyRenderPass(d, self.render_pass, null());
                vkDestroyImageView(d, self.depth_view, null());
                vkDestroyImage(d, self.depth_image, null());
                vkDestroyImageView(d, self.msaa_view, null());
                vkDestroyImage(d, self.msaa_image, null());
                vkDestroyImageView(d, self.color_view, null());
                vkDestroyImage(d, self.color_image, null());
                for i in 0..FRAMES {
                    vkDestroyFence(d, self.fence[i], null());
                }
                vkDestroyFence(d, self.xfer_fence, null());
                vkDestroyCommandPool(d, self.cmd_pool, null());
            }
            self.free_memory(self.depth_mem);
            self.free_memory(self.msaa_mem);
            self.free_memory(self.color_mem);
            // SAFETY: everything made from the device is gone
            unsafe { vkDestroyDevice(d, null()) };
            self.device = 0;
        }
        if self.instance != 0 {
            if self.messenger != 0 {
                // SAFETY: the name is NUL-terminated and the instance is valid
                let addr = unsafe { vkGetInstanceProcAddr(self.instance, b"vkDestroyDebugUtilsMessengerEXT\0".as_ptr()) };
                if addr != 0 {
                    // SAFETY: a function the loader returned for that name has exactly this signature
                    let destroy: DestroyMessengerFn = unsafe { std::mem::transmute::<usize, DestroyMessengerFn>(addr) };
                    destroy(self.instance, self.messenger, null());
                }
            }
            if self.surface != 0 {
                // SAFETY: the swapchain made from the surface is gone
                unsafe { vkDestroySurfaceKHR(self.instance, self.surface, null()) };
                self.surface = 0;
            }
            // SAFETY: the device and the surface are destroyed
            unsafe { vkDestroyInstance(self.instance, null()) };
            self.instance = 0;
        }
        if self.validating {
            let (e, w) = validation_counts();
            eprintln!("fangvk: validation reported {} errors and {} warnings", e, w);
        }
    }
}
