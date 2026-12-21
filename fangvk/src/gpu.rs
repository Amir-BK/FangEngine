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
// forces static meshes through a staging buffer even where they could be written directly. The window (xcb) is made by
// fangvk::window; this module only gets its connection and id.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use fang::camera::Camera;
use fang::color::Color;
use fang::font;
use fang::frame::Framebuffer;
use fang::math::Vec3;

use crate::mesh::{HordeInstance, Vertex, INSTANCE_BYTES, VERTEX_BYTES};
use crate::spv;
use crate::sys::*;

static VALIDATION_ERRORS: AtomicU32 = AtomicU32::new(0);
static VALIDATION_WARNINGS: AtomicU32 = AtomicU32::new(0);

// How many validation errors and warnings the layer has reported so far (always 0, 0 unless validation is on).
pub fn validation_counts() -> (u32, u32) {
    (VALIDATION_ERRORS.load(Ordering::SeqCst), VALIDATION_WARNINGS.load(Ordering::SeqCst))
}

const FRAME_PUSH_BYTES: u32 = 128;
const SKY_PUSH_BYTES: u32 = 96;
const DYNAMIC_BYTES: usize = 8 << 20;
const POOL_BLOCK_BYTES: u64 = 16 << 20; // a block of the mesh memory pool (a request larger than this gets a block of its own)
const POOL_ALIGN: u64 = 64; // every mesh starts at a multiple of this inside its block
const STAGING_BYTES: usize = 16 << 20; // the persistent staging buffer that uploads to device-local blocks go through
const MAX_FRAME_DIM: i32 = 8192; // the largest frame side (the largest a window-sized frame is drawn at)
const HUD_VERTEX_BYTES: usize = 12;
const HUD_MAX_VERTICES: usize = 60000;
const MODULES: usize = 7;
const BOUND_WORLD: u32 = 0; // the scenery pipelines, as bound_pipe says which one is bound
const BOUND_HORDE: u32 = 1;
const BOUND_BLEND: u32 = 2;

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

// One corner of an overlay rectangle: a position in normalized device coordinates and a colour. (Pixel positions are turned into
// these by hud_rect.)
#[repr(C)]
#[derive(Clone, Copy)]
struct HudVertex {
    x: f32,
    y: f32,
    color: [u8; 4],
}

// The window a Gpu presents to: the xcb connection and window id from fangvk::window::Window.
#[derive(Clone, Copy)]
pub struct WindowTarget {
    pub connection: usize,
    pub window: u32,
}

fn sub_u64(a: u64, b: u64) -> u64 {
    if a > b {
        a - b
    } else {
        0
    }
}

pub type MeshId = usize;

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

struct MeshSlot {
    live: bool,
    buffer: u64, // the block's buffer
    block: usize,
    offset: u64, // where the mesh starts in it
    bytes: u64, // the range it holds (aligned)
    vertices: u32,
    center: Vec3, // bounding sphere of the vertices as given (before the draw call's offset)
    radius: f32,
}

pub struct Gpu {
    width: i32,
    height: i32,
    validating: bool,
    instance: VkInstance,
    messenger: u64,
    phys: VkPhysicalDevice,
    device: VkDevice,
    queue: VkQueue,
    family: u32,
    mem: VkPhysicalDeviceMemoryProperties,
    max_allocations: u32,
    allocations: u32,
    samples: u32,
    depth_format: u32,
    device_name: String,
    staging: bool,
    cmd_pool: u64,
    cmd: VkCommandBuffer,
    xfer_cmd: VkCommandBuffer,
    fence: u64,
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
    dyn_buf: u64,
    dyn_mem: u64,
    dyn_ptr: *mut u8,
    dyn_cursor: usize,
    modules: [u64; MODULES],
    layout: u64,
    pipe_world: u64,
    pipe_sky: u64,
    pipe_hud: u64,
    pipe_horde: u64,
    pipe_blend: u64,
    horde_buf: u64,
    horde_mem: u64,
    horde_ptr: *mut u8,
    horde_poses: usize,      // pose regions in the horde buffer
    horde_pose_bytes: usize, // size of one region
    horde_inst_base: usize,  // where the instances start in the buffer
    horde_inst_cap: usize,   // how many instances fit
    horde_inst_used: usize,  // instances written this frame
    horde_verts: Vec<u32>,   // vertices in each pose region
    bound_pipe: u32,         // which of the scenery pipelines is bound (BOUND_WORLD, BOUND_HORDE, BOUND_BLEND)
    hud_verts: Vec<HudVertex>,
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
    acquire_sem: u64,
    render_sems: Vec<u64>,
    submitted: bool, // a frame is on the queue and its fence not yet waited for
    rebuild: bool,   // the swapchain no longer fits the window (or does not exist yet)
    minimized: bool, // the window has no area: nothing to present to
    recreations: u32,
    frame_resizes: u32,
    meshes: Vec<MeshSlot>,
    free_slots: Vec<usize>,
    pending_free: Vec<(usize, u64, u64)>, // ranges released while a frame that may draw them is in flight: (block, offset, bytes)
    blocks: Vec<Block>,
    pool_used: u64,
    staging_buf: u64,
    staging_mem: u64,
    staging_ptr: *mut u8,
    staging_size: usize,
    staging_used: usize,
    copies: Vec<StagedCopy>,
    in_frame: bool,
    frame_pc: [f32; 32],
    planes: [[f32; 4]; 6],
    dynamic_overflow: bool,
    pub stats: Stats,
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
        if width < 1 || height < 1 || width > 8192 || height > 8192 {
            return Err(format!("unsupported frame size {}x{}", width, height));
        }
        let mut g = Gpu::blank(width, height);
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
        if width < 1 || height < 1 || width > 8192 || height > 8192 {
            return Err(format!("unsupported frame size {}x{}", width, height));
        }
        let mut g = Gpu::blank(width, height);
        g.windowed = true;
        g.vsync = vsync;
        g.follow_window = follow;
        g.target = *target;
        // on an error `g` is dropped here and releases what had been made
        g.init()?;
        Ok(g)
    }

    fn blank(width: i32, height: i32) -> Gpu {
        Gpu {
            width: width,
            height: height,
            validating: false,
            instance: 0,
            messenger: 0,
            phys: 0,
            device: 0,
            queue: 0,
            family: 0,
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
            cmd_pool: 0,
            cmd: 0,
            xfer_cmd: 0,
            fence: 0,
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
            dyn_cursor: 0,
            modules: [0u64; MODULES],
            layout: 0,
            pipe_world: 0,
            pipe_sky: 0,
            pipe_hud: 0,
            pipe_horde: 0,
            pipe_blend: 0,
            horde_buf: 0,
            horde_mem: 0,
            horde_ptr: std::ptr::null_mut(),
            horde_poses: 0,
            horde_pose_bytes: 0,
            horde_inst_base: 0,
            horde_inst_cap: 0,
            horde_inst_used: 0,
            horde_verts: Vec::new(),
            bound_pipe: BOUND_WORLD,
            hud_verts: Vec::new(),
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
            acquire_sem: 0,
            render_sems: Vec::new(),
            submitted: false,
            rebuild: false,
            minimized: false,
            recreations: 0,
            frame_resizes: 0,
            meshes: Vec::new(),
            free_slots: Vec::new(),
            pending_free: Vec::new(),
            blocks: Vec::new(),
            pool_used: 0,
            staging_buf: 0,
            staging_mem: 0,
            staging_ptr: std::ptr::null_mut(),
            staging_size: 0,
            staging_used: 0,
            copies: Vec::new(),
            in_frame: false,
            frame_pc: [0.0f32; 32],
            planes: [[0.0f32; 4]; 6],
            dynamic_overflow: false,
            stats: Stats { triangles: 0, draws: 0, culled: 0, submit_us: 0, wait_us: 0, readback_us: 0, acquire_us: 0, present_us: 0 },
        }
    }

    fn init(&mut self) -> Result<(), String> {
        self.create_instance()?;
        if self.windowed {
            self.create_surface()?;
        }
        self.pick_device()?;
        self.create_device()?;
        self.create_commands()?;
        self.create_targets()?;
        self.create_render_pass()?;
        self.create_framebuffer()?;
        self.create_pipelines()?;
        self.create_dynamic_buffer()?;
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
        Ok(())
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
        if self.rebuild {
            if self.submitted {
                let f = self.fence;
                self.wait_fence(f)?;
                self.submitted = false;
                self.free_pending();
            }
            self.create_swapchain()?;
        }
        if self.minimized {
            return Ok(false);
        }
        let w = (self.sc_extent.width as i32).min(MAX_FRAME_DIM);
        let h = (self.sc_extent.height as i32).min(MAX_FRAME_DIM);
        if w < 1 || h < 1 || (w == self.width && h == self.height) {
            return Ok(false);
        }
        self.resize_frame(w, h)?;
        Ok(true)
    }

    // Makes the colour, depth and resolve images, the framebuffer and the readback buffer again at a new size. The queue is waited for
    // first. The pipelines keep their viewport (it is dynamic state), so nothing else depends on the size.
    fn resize_frame(&mut self, width: i32, height: i32) -> Result<(), String> {
        if self.in_frame {
            return Err("the frame size cannot change inside a frame".to_string());
        }
        // SAFETY: valid device
        unsafe { vkDeviceWaitIdle(self.device) };
        if self.submitted {
            let f = self.fence;
            self.wait_fence(f)?;
            self.submitted = false;
        }
        self.free_pending();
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
            exts.push(b"VK_KHR_xcb_surface\0".as_ptr());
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
            return Err("this Vulkan driver cannot present to an X window (it lacks VK_KHR_surface or VK_KHR_xcb_surface, or the validation layer is not installed)".to_string());
        }
        vk("vkCreateInstance", r)?;
        self.instance = inst;
        if self.validating {
            self.create_messenger()?;
        }
        Ok(())
    }

    fn create_surface(&mut self) -> Result<(), String> {
        let info = VkXcbSurfaceCreateInfoKHR { s_type: STRUCTURE_TYPE_XCB_SURFACE_CREATE_INFO_KHR, p_next: null(), flags: 0, connection: self.target.connection, window: self.target.window };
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

    fn create_commands(&mut self) -> Result<(), String> {
        let pinfo = VkCommandPoolCreateInfo { s_type: STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, p_next: null(), flags: COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT, queue_family_index: self.family };
        let mut pool: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateCommandPool(self.device, &pinfo, null(), &mut pool) };
        vk("vkCreateCommandPool", r)?;
        self.cmd_pool = pool;
        let ainfo = VkCommandBufferAllocateInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, p_next: null(), command_pool: pool, level: COMMAND_BUFFER_LEVEL_PRIMARY, command_buffer_count: 2 };
        let mut cmds: [VkCommandBuffer; 2] = [0usize; 2];
        // SAFETY: `cmds` has room for the 2 requested buffers
        let r = unsafe { vkAllocateCommandBuffers(self.device, &ainfo, cmds.as_mut_ptr()) };
        vk("vkAllocateCommandBuffers", r)?;
        self.cmd = cmds[0];
        self.xfer_cmd = cmds[1];
        let finfo = VkFenceCreateInfo { s_type: STRUCTURE_TYPE_FENCE_CREATE_INFO, p_next: null(), flags: 0 };
        let mut f: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateFence(self.device, &finfo, null(), &mut f) };
        vk("vkCreateFence", r)?;
        self.fence = f;
        let mut f2: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateFence(self.device, &finfo, null(), &mut f2) };
        vk("vkCreateFence", r)?;
        self.xfer_fence = f2;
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
        let info = VkImageCreateInfo {
            s_type: STRUCTURE_TYPE_IMAGE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            image_type: IMAGE_TYPE_2D,
            format: format,
            extent: extent3(self.width, self.height),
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
        let want: u32 = match std::env::var("FANG_VK_MSAA") {
            Ok(v) => v.parse::<u32>().unwrap_or(4),
            Err(_) => 4,
        };
        let ok = self.supported_samples(self.depth_format);
        let mut s = 1u32;
        for cand in [2u32, 4, 8] {
            if cand <= want && ok & cand != 0 {
                s = cand;
            }
        }
        self.samples = s;
        self.staging = match std::env::var("FANG_VK_STAGING") {
            Ok(v) => v == "1",
            Err(_) => false,
        };

        self.create_frame_images()
    }

    // The images of the frame (colour, the multisampled colour, depth) and the readback buffer, at the current width and height.
    fn create_frame_images(&mut self) -> Result<(), String> {
        let s = self.samples;
        let color_usage = IMAGE_USAGE_COLOR_ATTACHMENT_BIT | IMAGE_USAGE_TRANSFER_SRC_BIT;
        let (ci, cm, cv) = self.create_image(FORMAT_R8G8B8A8_UNORM, 1, color_usage, IMAGE_ASPECT_COLOR_BIT)?;
        self.color_image = ci;
        self.color_mem = cm;
        self.color_view = cv;
        if s > 1 {
            let (mi, mm, mv) = self.create_image(FORMAT_R8G8B8A8_UNORM, s, IMAGE_USAGE_COLOR_ATTACHMENT_BIT, IMAGE_ASPECT_COLOR_BIT)?;
            self.msaa_image = mi;
            self.msaa_mem = mm;
            self.msaa_view = mv;
        }
        let aspect = if self.depth_format == FORMAT_D32_SFLOAT { IMAGE_ASPECT_DEPTH_BIT } else { IMAGE_ASPECT_DEPTH_BIT | IMAGE_ASPECT_STENCIL_BIT };
        let (di, dm, dv) = self.create_image(self.depth_format, s, IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, aspect)?;
        self.depth_image = di;
        self.depth_mem = dm;
        self.depth_view = dv;

        let bytes = (self.width as u64) * (self.height as u64) * 4;
        let (rb, rm, _f) = self.create_buffer(bytes, BUFFER_USAGE_TRANSFER_DST_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
        self.readback_buf = rb;
        self.readback_mem = rm;
        self.readback_ptr = self.map(rm)?;
        Ok(())
    }

    // Releases what create_frame_images and create_framebuffer made (the device is idle).
    fn destroy_frame_targets(&mut self) {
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
            width: self.width as u32,
            height: self.height as u32,
            layers: 1,
        };
        let mut fb: u64 = 0;
        // SAFETY: the views belong to this device and match the render pass
        let r = unsafe { vkCreateFramebuffer(self.device, &finfo, null(), &mut fb) };
        vk("vkCreateFramebuffer", r)?;
        self.framebuffer = fb;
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
        self.modules[2] = self.shader_module(&spv::SKY_VERT)?;
        self.modules[3] = self.shader_module(&spv::SKY_FRAG)?;
        self.modules[4] = self.shader_module(&spv::HUD_VERT)?;
        self.modules[5] = self.shader_module(&spv::HUD_FRAG)?;
        self.modules[6] = self.shader_module(&spv::HORDE_VERT)?;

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
        let infos: [VkGraphicsPipelineCreateInfo; 5] = [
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
                subpass: 0,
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
                subpass: 0,
                base_pipeline_handle: 0,
                base_pipeline_index: -1,
            },
        ];
        let mut pipes: [u64; 5] = [0u64; 5];
        // SAFETY: the infos and all they point to (locals above) live until the call returns; `pipes` has room for five
        let r = unsafe { vkCreateGraphicsPipelines(self.device, 0, 5, infos.as_ptr(), null(), pipes.as_mut_ptr()) };
        // a failed call may still have made some of them, so keep whatever handles there are
        self.pipe_sky = pipes[0];
        self.pipe_world = pipes[1];
        self.pipe_hud = pipes[2];
        self.pipe_horde = pipes[3];
        self.pipe_blend = pipes[4];
        vk("vkCreateGraphicsPipelines", r)?;
        Ok(())
    }

    fn create_dynamic_buffer(&mut self) -> Result<(), String> {
        let (b, m, _f) = self.create_buffer(DYNAMIC_BYTES as u64, BUFFER_USAGE_VERTEX_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
        self.dyn_buf = b;
        self.dyn_mem = m;
        self.dyn_ptr = self.map(m)?;
        Ok(())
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
        let mut slot = MeshSlot { live: true, buffer: 0, block: 0, offset: 0, bytes: 0, vertices: verts.len() as u32, center: Vec3::ZERO, radius: 0.0 };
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
            let bytes = verts.len() * VERTEX_BYTES;
            let src = verts.as_ptr() as *const u8;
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

    // Room for `bytes` bytes in the pool, written from `src`: (block, offset, bytes taken).
    fn upload_bytes(&mut self, src: *const u8, bytes: usize) -> Result<(usize, u64, u64), String> {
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
        // no room: a new block
        let size = need.max(POOL_BLOCK_BYTES);
        let usage = BUFFER_USAGE_VERTEX_BUFFER_BIT | BUFFER_USAGE_TRANSFER_DST_BIT;
        let visible = MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT;
        let mut made = None;
        if !self.staging {
            let (buf, mem, flags) = self.create_buffer(size, usage, 0, MEMORY_PROPERTY_DEVICE_LOCAL_BIT | visible)?;
            if flags & visible == visible {
                made = Some((buf, mem, true));
            } else {
                self.destroy_buffer(buf, mem);
            }
        }
        let (buf, mem, direct) = match made {
            Some(x) => x,
            None => {
                let (buf, mem, _flags) = self.create_buffer(size, usage, 0, MEMORY_PROPERTY_DEVICE_LOCAL_BIT)?;
                (buf, mem, false)
            }
        };
        let mut ptr: *mut u8 = std::ptr::null_mut();
        if direct {
            ptr = match self.map(mem) {
                Ok(p) => p,
                Err(e) => {
                    self.destroy_buffer(buf, mem);
                    return Err(e);
                }
            };
        }
        let mut free: Vec<(u64, u64)> = Vec::new();
        if size > need {
            free.push((need, size - need));
        }
        self.blocks.push(Block { buffer: buf, memory: mem, size: size, ptr: ptr, free: free });
        self.pool_used += need;
        Ok((self.blocks.len() - 1, 0, need))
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

    // Queues a copy of `bytes` bytes from `src` to a device-local block through the staging buffer.
    fn stage(&mut self, src: *const u8, bytes: usize, block: usize, offset: u64) -> Result<(), String> {
        let visible = MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT;
        if self.staging_buf != 0 && bytes > self.staging_size {
            // a mesh bigger than the staging buffer: send what is queued, and make a staging buffer that fits
            self.flush_uploads()?;
            let (b, m) = (self.staging_buf, self.staging_mem);
            self.destroy_buffer(b, m);
            self.staging_buf = 0;
            self.staging_mem = 0;
            self.staging_ptr = std::ptr::null_mut();
            self.staging_size = 0;
        }
        if self.staging_buf == 0 {
            let size = STAGING_BYTES.max((bytes + 0xfffff) & !0xfffff);
            let (b, m, _f) = self.create_buffer(size as u64, BUFFER_USAGE_TRANSFER_SRC_BIT, visible, 0)?;
            let p = match self.map(m) {
                Ok(p) => p,
                Err(e) => {
                    self.destroy_buffer(b, m);
                    return Err(e);
                }
            };
            self.staging_buf = b;
            self.staging_mem = m;
            self.staging_ptr = p;
            self.staging_size = size;
            self.staging_used = 0;
        }
        if self.staging_used + bytes > self.staging_size {
            self.flush_uploads()?;
        }
        // SAFETY: the staging buffer is mapped whole, [used, used + bytes) is inside it, and `src` has `bytes` bytes
        unsafe { std::ptr::copy_nonoverlapping(src, self.staging_ptr.add(self.staging_used), bytes) };
        self.copies.push(StagedCopy { dst: self.blocks[block].buffer, dst_offset: offset, src_offset: self.staging_used as u64, size: bytes as u64 });
        self.staging_used = (self.staging_used + bytes + (POOL_ALIGN as usize) - 1) / (POOL_ALIGN as usize) * (POOL_ALIGN as usize);
        if self.in_frame {
            // a frame is being recorded and may draw this mesh: it has to be there already
            self.flush_uploads()?;
        }
        Ok(())
    }

    // Sends the queued staging copies to the queue (one submission) and waits for them. Nothing queued: nothing happens.
    fn flush_uploads(&mut self) -> Result<(), String> {
        if self.copies.is_empty() {
            return Ok(());
        }
        let begin = VkCommandBufferBeginInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, p_next: null(), flags: COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, p_inheritance_info: null() };
        // SAFETY: the transfer command buffer is idle (every use waits for its fence)
        let r = unsafe { vkBeginCommandBuffer(self.xfer_cmd, &begin) };
        vk("vkBeginCommandBuffer", r)?;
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
            unsafe { vkCmdCopyBuffer(self.xfer_cmd, self.staging_buf, dst, regions.len() as u32, regions.as_ptr()) };
        }
        // SAFETY: the command buffer is recording
        let r = unsafe { vkEndCommandBuffer(self.xfer_cmd) };
        vk("vkEndCommandBuffer", r)?;
        let cmds: [VkCommandBuffer; 1] = [self.xfer_cmd];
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
        self.wait_fence(self.xfer_fence)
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
        self.free_slots.push(id);
        if bytes == 0 {
            return;
        }
        if self.in_frame || self.submitted {
            // the command buffer being recorded, or a frame still on the queue, may draw it: the range is reused when that frame is done
            self.pending_free.push((block, offset, bytes));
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
        self.sync_window()?;
        self.flush_uploads()?;
        // windowed frames are not waited for when they are submitted: the command buffer, the dynamic vertex buffer and any mesh
        // released since then are free again only now
        let mut waited_us: u64 = 0;
        if self.submitted {
            let tw = Instant::now();
            let f = self.fence;
            self.wait_fence(f)?;
            self.submitted = false;
            waited_us = tw.elapsed().as_micros() as u64;
            self.free_pending();
        }
        let aspect = (self.width as f32) / (self.height as f32);
        let view = camera.view_matrix();
        let proj = camera.projection(aspect);
        let vp = proj.mul(&view);
        let l = env.light_dir.normalized();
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
        for k in 0..6 {
            let row = k / 2;
            let sign: f32 = if k % 2 == 0 { 1.0 } else { -1.0 };
            let mut p = [0.0f32; 4];
            for c in 0..4 {
                p[c] = vp.m[c * 4 + 3] + sign * vp.m[c * 4 + row];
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

        let begin = VkCommandBufferBeginInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, p_next: null(), flags: COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, p_inheritance_info: null() };
        // SAFETY: the command buffer is idle: the last frame waited for its fence
        let r = unsafe { vkBeginCommandBuffer(self.cmd, &begin) };
        vk("vkBeginCommandBuffer", r)?;
        self.in_frame = true;
        let clears: [VkClearValue; 3] = [
            VkClearValue { v: [self.frame_pc[28], self.frame_pc[29], self.frame_pc[30], 1.0] },
            VkClearValue { v: [0.0, 0.0, 0.0, 0.0] },
            VkClearValue { v: [0.0, 0.0, 0.0, 0.0] },
        ];
        let rp = VkRenderPassBeginInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
            p_next: null(),
            render_pass: self.render_pass,
            framebuffer: self.framebuffer,
            render_area: VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: self.width as u32, height: self.height as u32 } },
            clear_value_count: 2,
            p_clear_values: clears.as_ptr(),
        };
        // SAFETY: the command buffer is recording; the clear values (colour, then depth) match the attachments
        unsafe { vkCmdBeginRenderPass(self.cmd, &rp, SUBPASS_CONTENTS_INLINE) };
        let viewport = VkViewport { x: 0.0, y: 0.0, width: self.width as f32, height: self.height as f32, min_depth: 0.0, max_depth: 1.0 };
        let scissor = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: self.width as u32, height: self.height as u32 } };
        // SAFETY: recording; every pipeline has viewport and scissor as dynamic state, and they hold for the rest of the pass
        unsafe {
            vkCmdSetViewport(self.cmd, 0, 1, &viewport);
            vkCmdSetScissor(self.cmd, 0, 1, &scissor);
        }
        // SAFETY: recording; the pipeline belongs to this render pass; the constants are SKY_PUSH_BYTES long
        unsafe {
            vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.pipe_sky);
            vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, SKY_PUSH_BYTES, sky.as_ptr() as *const u8);
            vkCmdDraw(self.cmd, 3, 1, 0, 0);
            vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.pipe_world);
        }
        self.dyn_cursor = 0;
        self.horde_inst_used = 0;
        self.bound_pipe = BOUND_WORLD;
        self.dynamic_overflow = false;
        self.stats = Stats { triangles: 0, draws: 0, culled: 0, submit_us: 0, wait_us: 0, readback_us: 0, acquire_us: 0, present_us: 0 };
        self.stats.wait_us = waited_us;
        Ok(())
    }

    // Frees the meshes that were released while a frame that might draw them was in flight.
    fn free_pending(&mut self) {
        let pending: Vec<(usize, u64, u64)> = std::mem::take(&mut self.pending_free);
        for (b, o, n) in pending {
            self.pool_free(b, o, n);
        }
    }

    // ---- overlay (HUD) ---------------------------------------------------------------------------------------------

    // Adds a solid rectangle to the overlay, drawn over the finished picture at the end of the frame. Pixel coordinates are those
    // of the frame (the top left is 0, 0), whatever the size of the window. Drawn in the order they are added.
    pub fn hud_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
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

    // Adds text in fang's 5x7 font to the overlay, as the rectangles of its lit pixels: a row of a glyph is one rectangle per run
    // of lit pixels. A pixel of the font is `scale` pixels of the frame; a character advances 6 of them.
    pub fn hud_text(&mut self, x: i32, y: i32, scale: i32, c: Color, text: &str) {
        let bytes = text.as_bytes();
        let mut cx = x;
        for i in 0..bytes.len() {
            let rows = font::glyph_rows(bytes[i]);
            for row in 0..7 {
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
                    self.hud_rect(cx + (start as i32) * scale, y + (row as i32) * scale, ((col - start) as i32) * scale, scale, c);
                }
            }
            cx += 6 * scale;
        }
    }

    // Draws the overlay inside the render pass (so it is part of the picture that is read back or presented) and empties it.
    fn record_overlay(&mut self) {
        if self.hud_verts.is_empty() || !self.in_frame {
            self.hud_verts.clear();
            return;
        }
        let bytes = self.hud_verts.len() * HUD_VERTEX_BYTES;
        if self.dyn_cursor + bytes > DYNAMIC_BYTES {
            self.dynamic_overflow = true;
            self.hud_verts.clear();
            return;
        }
        // SAFETY: dyn_ptr maps DYNAMIC_BYTES bytes and the range [cursor, cursor + bytes) is inside them
        unsafe { std::ptr::copy_nonoverlapping(self.hud_verts.as_ptr() as *const u8, self.dyn_ptr.add(self.dyn_cursor), bytes) };
        let offs: [u64; 1] = [self.dyn_cursor as u64];
        let bufs: [u64; 1] = [self.dyn_buf];
        // SAFETY: recording inside the render pass; the overlay pipeline belongs to it; the vertices were just written
        unsafe {
            vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.pipe_hud);
            vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, self.hud_verts.len() as u32, 1, 0, 0);
        }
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

    fn push_frame(&mut self, offset: Vec3) {
        self.frame_pc[16] = offset.x;
        self.frame_pc[17] = offset.y;
        self.frame_pc[18] = offset.z;
        // SAFETY: recording; frame_pc is FRAME_PUSH_BYTES long
        unsafe { vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, self.frame_pc.as_ptr() as *const u8) };
    }

    // Draws an uploaded mesh translated by `offset`. Meshes outside the view are skipped here. Returns false if it was.
    pub fn draw_mesh(&mut self, id: MeshId, offset: Vec3) -> bool {
        if !self.in_frame || id >= self.meshes.len() || !self.meshes[id].live || self.meshes[id].vertices == 0 {
            return false;
        }
        let center = self.meshes[id].center + offset;
        if !self.visible(center, self.meshes[id].radius) {
            self.stats.culled += 1;
            return false;
        }
        let buf = self.meshes[id].buffer;
        let n = self.meshes[id].vertices;
        self.use_world_pipeline();
        self.push_frame(offset);
        let offs: [u64; 1] = [self.meshes[id].offset];
        let bufs: [u64; 1] = [buf];
        // SAFETY: recording with the scenery pipeline bound; the buffer holds `n` vertices
        unsafe {
            vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, n, 1, 0, 0);
        }
        self.stats.draws += 1;
        self.stats.triangles += n / 3;
        true
    }

    // Draws vertices that exist for this frame only (they are copied into the dynamic buffer), already in the renderer's
    // space. Returns false if they did not fit.
    pub fn draw_dynamic(&mut self, verts: &[Vertex]) -> bool {
        if !self.in_frame || verts.is_empty() {
            return false;
        }
        let bytes = verts.len() * VERTEX_BYTES;
        if self.dyn_cursor + bytes > DYNAMIC_BYTES {
            self.dynamic_overflow = true;
            return false;
        }
        // SAFETY: dyn_ptr maps DYNAMIC_BYTES bytes and the range [cursor, cursor + bytes) is inside them
        unsafe { std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, self.dyn_ptr.add(self.dyn_cursor), bytes) };
        self.use_world_pipeline();
        self.push_frame(Vec3::ZERO);
        let offs: [u64; 1] = [self.dyn_cursor as u64];
        let bufs: [u64; 1] = [self.dyn_buf];
        // SAFETY: recording with the scenery pipeline bound; the vertices were just written at that offset
        unsafe {
            vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, verts.len() as u32, 1, 0, 0);
        }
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
        if self.dyn_cursor + bytes > DYNAMIC_BYTES {
            self.dynamic_overflow = true;
            return false;
        }
        // SAFETY: dyn_ptr maps DYNAMIC_BYTES bytes and the range [cursor, cursor + bytes) is inside them
        unsafe { std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, self.dyn_ptr.add(self.dyn_cursor), bytes) };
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
        self.dyn_cursor += (bytes + 15) & !15usize;
        self.stats.draws += 1;
        self.stats.triangles += (verts.len() / 3) as u32;
        true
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
            }
            // SAFETY: recording inside the render pass; the pipeline belongs to it
            unsafe { vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, pipe) };
            self.bound_pipe = which;
        }
    }

    // ---- instanced meshes (a crowd) ---------------------------------------------------------------------------------

    // Reserves the memory instanced drawing uses, once and for good: `poses` regions that each hold up to `verts_per_pose`
    // vertices (a posed mesh, see horde_set_pose) and room for `instances` instances per frame, all in one persistently mapped
    // buffer. Nothing is allocated per frame. Asking again for no more than what is reserved does nothing.
    pub fn horde_reserve(&mut self, poses: usize, verts_per_pose: usize, instances: usize) -> Result<(), String> {
        if self.horde_buf != 0 {
            if poses <= self.horde_poses && verts_per_pose * VERTEX_BYTES <= self.horde_pose_bytes && instances <= self.horde_inst_cap {
                return Ok(());
            }
            return Err("the instancing buffer is already reserved, with less room than asked for".to_string());
        }
        let pose_bytes = (verts_per_pose * VERTEX_BYTES + 15) & !15usize;
        let base = poses * pose_bytes;
        let total = base + instances * INSTANCE_BYTES;
        if total == 0 {
            return Ok(());
        }
        let (b, m, _f) = self.create_buffer(total as u64, BUFFER_USAGE_VERTEX_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
        self.horde_buf = b;
        self.horde_mem = m;
        self.horde_ptr = self.map(m)?;
        self.horde_poses = poses;
        self.horde_pose_bytes = pose_bytes;
        self.horde_inst_base = base;
        self.horde_inst_cap = instances;
        self.horde_verts = vec![0u32; poses];
        Ok(())
    }

    // Writes the vertices of one posed mesh (flat-shaded triangles in the mesh's own space, as mesh::push_skinned makes them with
    // an identity model) into pose region `slot`, where horde_draw finds them. Call after begin_frame (the previous frame, which
    // may be reading the buffer, has been waited for by then). False if the vertices do not fit the region.
    pub fn horde_set_pose(&mut self, slot: usize, verts: &[Vertex]) -> bool {
        let bytes = verts.len() * VERTEX_BYTES;
        if self.horde_buf == 0 || slot >= self.horde_poses || bytes > self.horde_pose_bytes {
            return false;
        }
        if !verts.is_empty() {
            // SAFETY: the region [slot * pose_bytes, + bytes) is inside the mapping and `verts` has `bytes` bytes
            unsafe { std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, self.horde_ptr.add(slot * self.horde_pose_bytes), bytes) };
        }
        self.horde_verts[slot] = verts.len() as u32;
        true
    }

    // Draws pose region `slot` once for every instance in `inst`: one instanced draw call, the instances copied into the
    // instance part of the buffer. Instances outside the view should be left out by the caller (the vertex work is per instance).
    // False if nothing was drawn (no such pose, nothing to draw, or the instance space of the frame is used up).
    pub fn horde_draw(&mut self, slot: usize, inst: &[HordeInstance]) -> bool {
        if !self.in_frame || self.horde_buf == 0 || slot >= self.horde_poses || inst.is_empty() {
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
        let at = self.horde_inst_base + self.horde_inst_used * INSTANCE_BYTES;
        // SAFETY: the instances [used, used + len) are inside the mapped instance part of the buffer
        unsafe { std::ptr::copy_nonoverlapping(inst.as_ptr() as *const u8, self.horde_ptr.add(at), inst.len() * INSTANCE_BYTES) };
        self.push_frame(Vec3::ZERO);
        self.use_pipeline(BOUND_HORDE);
        let offs: [u64; 2] = [(slot * self.horde_pose_bytes) as u64, at as u64];
        let bufs: [u64; 2] = [self.horde_buf, self.horde_buf];
        // SAFETY: recording with the horde pipeline bound; binding 0 holds `verts` vertices at the pose region, binding 1 one instance
        // per drawn instance at `at`
        unsafe {
            vkCmdBindVertexBuffers(self.cmd, 0, 2, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, verts, inst.len() as u32, 0, 0);
        }
        self.horde_inst_used += inst.len();
        self.stats.draws += 1;
        self.stats.triangles += (verts / 3) * (inst.len() as u32);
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
        self.record_overlay();
        // SAFETY: recording, inside the render pass
        unsafe { vkCmdEndRenderPass(self.cmd) };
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
        let cmds: [VkCommandBuffer; 1] = [self.cmd];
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
        let r = unsafe { vkQueueSubmit(self.queue, 1, &submit, self.fence) };
        vk("vkQueueSubmit", r)?;
        let t1 = Instant::now();
        self.wait_fence(self.fence)?;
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
        self.free_pending();
        if self.dynamic_overflow {
            return Err(format!("the dynamic vertex buffer ({} bytes) or the instance space overflowed", DYNAMIC_BYTES));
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
        self.record_overlay();
        // SAFETY: recording, inside the render pass
        unsafe { vkCmdEndRenderPass(self.cmd) };
        if capturing {
            self.record_readback();
        }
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
            // SAFETY: valid device, swapchain and semaphore (unsignaled: the last use was waited for); `index` is a valid out pointer
            let r = unsafe { vkAcquireNextImageKHR(self.device, self.swapchain, u64::MAX, self.acquire_sem, 0, &mut index) };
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
        let cmds: [VkCommandBuffer; 1] = [self.cmd];
        let wait_sems: [u64; 1] = [self.acquire_sem];
        let wait_stage: [u32; 1] = [PIPELINE_STAGE_TRANSFER_BIT];
        let signal_sems: [u64; 1] = [if have { self.render_sems[index as usize] } else { 0 }];
        let submit = VkSubmitInfo {
            s_type: STRUCTURE_TYPE_SUBMIT_INFO,
            p_next: null(),
            wait_semaphore_count: if have { 1 } else { 0 },
            p_wait_semaphores: wait_sems.as_ptr(),
            p_wait_dst_stage_mask: wait_stage.as_ptr(),
            command_buffer_count: 1,
            p_command_buffers: cmds.as_ptr(),
            signal_semaphore_count: if have { 1 } else { 0 },
            p_signal_semaphores: signal_sems.as_ptr(),
        };
        // SAFETY: the submit info points at live locals; the fence is unsignaled
        let r = unsafe { vkQueueSubmit(self.queue, 1, &submit, self.fence) };
        vk("vkQueueSubmit", r)?;
        self.submitted = true;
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
            let f = self.fence;
            self.wait_fence(f)?;
            self.submitted = false;
            self.free_pending();
            let n = (self.width as usize) * (self.height as usize) * 4;
            if let Some(fb) = capture {
                // SAFETY: the readback buffer is mapped, holds n bytes, and the fence says the GPU is done with it; fb.color has n bytes
                unsafe { memcpy(fb.color.as_mut_ptr() as *mut std::ffi::c_void, self.readback_ptr as *const std::ffi::c_void, n) };
            }
        }
        if self.dynamic_overflow {
            return Err(format!("the dynamic vertex buffer ({} bytes) or the instance space overflowed", DYNAMIC_BYTES));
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
        let info = VkSemaphoreCreateInfo { s_type: STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, p_next: null(), flags: 0 };
        let mut sem: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateSemaphore(self.device, &info, null(), &mut sem) };
        vk("vkCreateSemaphore", r)?;
        self.acquire_sem = sem;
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
        if self.submitted {
            // a frame is on the queue (it is done now): its fence is signaled and has to be reset before the next submit
            let f = self.fence;
            self.wait_fence(f)?;
            self.submitted = false;
        }
        self.free_pending();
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
            self.free_pending();
            let blocks: Vec<Block> = std::mem::take(&mut self.blocks);
            for b in blocks.iter() {
                self.destroy_buffer(b.buffer, b.memory);
            }
            let (b, m) = (self.staging_buf, self.staging_mem);
            self.destroy_buffer(b, m);
            let (b, m) = (self.dyn_buf, self.dyn_mem);
            self.destroy_buffer(b, m);
            let (b, m) = (self.horde_buf, self.horde_mem);
            self.destroy_buffer(b, m);
            let (b, m) = (self.readback_buf, self.readback_mem);
            self.destroy_buffer(b, m);
            self.destroy_render_sems();
            let d = self.device;
            if self.acquire_sem != 0 {
                // SAFETY: made from this device; the queue is idle
                unsafe { vkDestroySemaphore(d, self.acquire_sem, null()) };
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
                vkDestroyFence(d, self.fence, null());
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
