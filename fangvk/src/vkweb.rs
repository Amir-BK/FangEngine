// fangvk::vkweb - the browser build's Vulkan: the functions that sys.rs declares, written on top of WebGPU, so that the renderer
// (gpu.rs and the rest) is the same source everywhere. Only what this crate calls is here, and only as far as this crate uses it: it is not
// a Vulkan driver.
//
// This half reads the Vulkan structs and turns them into plain lists of 32-bit words; web/gpu.mjs, the other half, makes the WebGPU
// objects from them. The imports (module "gpu") are few: `make` and `drop` an object, `submit` recorded commands, and three questions about
// the device and the canvas. The lists are described at MAKE_* and OP_* below; web/gpu.mjs has the same numbers.
//
// How the two differ, and what is done about it:
// - Commands are recorded here as words and replayed at vkQueueSubmit, so a frame crosses into JavaScript once.
// - Memory that the program maps is ordinary memory of the program. gpu.mjs copies the parts that the submitted draws read (it knows them
//   from the draws) to the GPU's buffer at the submit; a copy out of such a buffer (the staging buffer) is a write to the queue.
// - Because of those copies nothing ever waits for the GPU: fences are always done, and WebGPU keeps the order by itself. Barriers and
//   image layouts are nothing here.
// - Push constants go into a uniform block at set 2 (tools/shaders-web.sh rewrites the shaders for that and for the bindings).
// - The second subpass of the cloud pass becomes a second render pass that loads what the first one stored, the depth read-only.
// - Reading a picture back cannot be waited for, so the program's own copy of it (a Framebuffer) stays black here. The last one asked for
//   can be had from the page's side afterwards (`picture` in web/gpu.mjs): that is what tools/check-web.mjs compares with the native build.

use crate::sys::*;
use std::cell::RefCell;

#[link(wasm_import_module = "gpu")]
unsafe extern "C" {
    // `out`: 2 words: 1 if 32-bit float textures can be filtered, the largest texture side
    fn caps(out: *mut u32);
    // the adapter's name as UTF-8, at most `room` bytes; returns the length
    fn name(out: *mut u8, room: u32) -> u32;
    // the canvas, in pixels: 2 words
    fn canvas(out: *mut u32);
    fn make(kind: u32, id: u32, words: *const u32, count: u32);
    // (`drop` in web/gpu.mjs)
    #[link_name = "drop"]
    fn discard(kind: u32, id: u32);
    // `pushes`: how many times push constants are set in it (the room they need)
    fn submit(words: *const u32, count: u32, pushes: u32);
}

// The kinds of object, with the words `make` gets for each. NONE stands for "no such thing" in a list.
const NONE: u32 = u32::MAX;
const MAKE_BUFFER: u32 = 1; // size, usage, address of its mapped memory (0: not mapped)
const MAKE_IMAGE: u32 = 2; // format, width, height, samples, usage
const MAKE_VIEW: u32 = 3; // image
const MAKE_SAMPLER: u32 = 4; // mag filter, min filter, address mode u, v, compare on, compare op
const MAKE_MODULE: u32 = 5; // the shader's place in web/shaders.mjs
const MAKE_LAYOUT: u32 = 6; // (pipeline layout) nothing: what a pipeline binds is read from its shaders
const MAKE_PASS: u32 = 7; // attachments: count, then format, samples, load op, store op of each; subpasses: count, then of each: colour count, (attachment, resolve attachment) of each, depth attachment, depth read-only
const MAKE_FRAMEBUFFER: u32 = 8; // width, height, count, views
const MAKE_PIPELINE: u32 = 9; // see vkCreateGraphicsPipelines
const MAKE_COMPUTE: u32 = 10; // module
const MAKE_SET: u32 = 11; // nothing
const WRITE_SET: u32 = 12; // (of a set) binding, descriptor type, then sampler, view or buffer, offset, range (0: all)
const MAKE_CANVAS_IMAGE: u32 = 13; // width, height

// The commands: a word for which, then its arguments.
const OP_BEGIN_PASS: u32 = 1; // pass, framebuffer, clear value count, 4 floats each
const OP_NEXT_SUBPASS: u32 = 2;
const OP_END_PASS: u32 = 3;
const OP_PIPELINE: u32 = 4; // pipeline
const OP_VIEWPORT: u32 = 5; // 6 floats
const OP_SCISSOR: u32 = 6; // x, y, width, height
const OP_BLEND: u32 = 7; // 4 floats
const OP_VERTEX_BUFFERS: u32 = 8; // first, count, (buffer, offset) each
const OP_PUSH: u32 = 9; // offset (words), count, words
const OP_DRAW: u32 = 10; // vertices, instances, first vertex, first instance
const OP_COPY_BUFFER: u32 = 11; // from, to, from offset, to offset, size
const OP_COPY_TO_IMAGE: u32 = 12; // buffer, image, offset, row length (texels), x, y, width, height
const OP_BLIT: u32 = 13; // from, to, x0 y0 x1 y1 there, linear
const OP_CLEAR: u32 = 14; // image, 4 floats
const OP_DISPATCH: u32 = 15; // x, y, z
const OP_SETS: u32 = 16; // first, count, sets
const OP_READ: u32 = 17; // image, width, height
const OP_INDEX_BUFFER: u32 = 18; // buffer, offset (of 32-bit indices)
const OP_DRAW_INDEXED: u32 = 19; // indices, instances, first index, vertex offset, first instance

const MEMORY_DEVICE: u32 = 0; // the two memory types: the GPU's, which cannot be mapped, and the program's
const MEMORY_HOST: u32 = 1;
const ALIGN: usize = 16;

struct Memory {
    id: u64,
    bytes: Vec<u128>, // empty for the GPU's own (nothing is kept for it: WebGPU places its objects itself)
}

struct Buffer {
    id: u64,
    size: u64,
    usage: u32,
}

struct Image {
    id: u64,
    size: u64,
}

struct State {
    last: u64, // the last handle given out (they are never used twice)
    memory: Vec<Memory>,
    buffers: Vec<Buffer>,
    images: Vec<Image>,
    sets: Vec<(u64, u64)>, // a descriptor pool and a set from it
    commands: Vec<Vec<u32>>, // a command buffer is its place here plus one
    pushes: Vec<u32>,
    words: Vec<u32>, // of the submit being put together
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State { last: 0, memory: Vec::new(), buffers: Vec::new(), images: Vec::new(), sets: Vec::new(), commands: Vec::new(), pushes: Vec::new(), words: Vec::new() }) };
}

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn new_id() -> u64 {
    with(|s| {
        s.last += 1;
        s.last
    })
}

fn made(kind: u32, words: &[u32]) -> u64 {
    let id = new_id();
    // SAFETY: the words are read before the call returns
    unsafe { make(kind, id as u32, words.as_ptr(), words.len() as u32) };
    id
}

fn gone(kind: u32, id: u64) {
    if id != 0 {
        // SAFETY: a number; an unknown one is ignored
        unsafe { discard(kind, id as u32) };
    }
}

fn record(cmd: VkCommandBuffer, op: u32, words: &[u32]) {
    with(|s| {
        let c = &mut s.commands[cmd - 1];
        c.push(op);
        c.extend_from_slice(words);
    })
}

// `n` things from a pointer that may be null when there are none.
unsafe fn list<'a, T>(p: *const T, n: u32) -> &'a [T] {
    if n == 0 || p.is_null() {
        return &[];
    }
    // SAFETY: the caller's struct says there are n
    unsafe { std::slice::from_raw_parts(p, n as usize) }
}

// ---- the device -------------------------------------------------------------------------------------------------------

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateInstance(_info: *const VkInstanceCreateInfo, _alloc: *const u8, instance: *mut VkInstance) -> i32 {
    unsafe { *instance = 1 };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyInstance(_instance: VkInstance, _alloc: *const u8) {}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkEnumeratePhysicalDevices(_instance: VkInstance, count: *mut u32, devices: *mut VkPhysicalDevice) -> i32 {
    unsafe {
        *count = 1;
        if !devices.is_null() {
            *devices = 1;
        }
    }
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetPhysicalDeviceProperties(_device: VkPhysicalDevice, props: *mut VkPhysicalDeviceProperties) {
    let mut c = [0u32; 2];
    unsafe {
        caps(c.as_mut_ptr());
        let p = &mut *props;
        p.api_version = 1 << 22;
        p.device_type = PHYSICAL_DEVICE_TYPE_OTHER;
        let n = name(p.device_name.as_mut_ptr(), 255) as usize;
        p.device_name[n.min(255)] = 0;
        p.limits.max_image_dimension_2d = c[1];
        p.limits.max_uniform_buffer_range = 65536;
        p.limits.max_storage_buffer_range = 128 << 20;
        p.limits.max_push_constants_size = 128;
        p.limits.max_memory_allocation_count = 4096;
        // WebGPU's guaranteed limits
        let at = &mut p.limits as *mut VkPhysicalDeviceLimits as *mut u8;
        for i in 0..3 {
            (at.add(LIMITS_COMPUTE_WORK_GROUP_COUNT_AT + i * 4) as *mut u32).write_unaligned(65535);
            (at.add(LIMITS_COMPUTE_WORK_GROUP_SIZE_AT + i * 4) as *mut u32).write_unaligned(if i == 2 { 64 } else { 256 });
        }
        (at.add(LIMITS_COMPUTE_WORK_GROUP_INVOCATIONS_AT) as *mut u32).write_unaligned(256);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetPhysicalDeviceQueueFamilyProperties(_device: VkPhysicalDevice, count: *mut u32, props: *mut VkQueueFamilyProperties) {
    unsafe {
        *count = 1;
        if !props.is_null() {
            (*props).queue_flags = QUEUE_GRAPHICS_BIT | QUEUE_COMPUTE_BIT;
            (*props).queue_count = 1;
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetPhysicalDeviceMemoryProperties(_device: VkPhysicalDevice, props: *mut VkPhysicalDeviceMemoryProperties) {
    unsafe {
        let p = &mut *props;
        p.memory_type_count = 2;
        p.memory_types[MEMORY_DEVICE as usize] = VkMemoryType { property_flags: MEMORY_PROPERTY_DEVICE_LOCAL_BIT, heap_index: 0 };
        p.memory_types[MEMORY_HOST as usize] = VkMemoryType { property_flags: MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT | MEMORY_PROPERTY_HOST_CACHED_BIT, heap_index: 0 };
        p.memory_heap_count = 1;
        p.memory_heaps[0] = VkMemoryHeap { size: 1 << 32, flags: 1 };
    }
}

fn format_features(format: u32) -> u32 {
    let mut c = [0u32; 2];
    // SAFETY: room for the 2 words
    unsafe { caps(c.as_mut_ptr()) };
    let moved = FORMAT_FEATURE_SAMPLED_IMAGE_BIT | FORMAT_FEATURE_TRANSFER_SRC_BIT | FORMAT_FEATURE_TRANSFER_DST_BIT;
    let linear = FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT;
    match format {
        FORMAT_R8_UNORM => moved | linear | FORMAT_FEATURE_COLOR_ATTACHMENT_BIT,
        FORMAT_R8G8B8A8_UNORM | FORMAT_B8G8R8A8_UNORM => moved | linear | FORMAT_FEATURE_COLOR_ATTACHMENT_BIT | FORMAT_FEATURE_BLIT_SRC_BIT | FORMAT_FEATURE_BLIT_DST_BIT,
        FORMAT_R16G16B16A16_SFLOAT => moved | linear | FORMAT_FEATURE_COLOR_ATTACHMENT_BIT,
        // (no R16_UNORM: where WebGPU has it at all, it cannot be filtered)
        FORMAT_R32_SFLOAT => moved | FORMAT_FEATURE_COLOR_ATTACHMENT_BIT | if c[0] != 0 { linear } else { 0 },
        // (linear: a shadow map's comparisons are filtered)
        FORMAT_D32_SFLOAT => FORMAT_FEATURE_SAMPLED_IMAGE_BIT | linear | FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT,
        _ => 0,
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetPhysicalDeviceFormatProperties(_device: VkPhysicalDevice, format: u32, props: *mut VkFormatProperties) {
    unsafe { *props = VkFormatProperties { linear_tiling_features: 0, optimal_tiling_features: format_features(format), buffer_features: 0 } };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetPhysicalDeviceImageFormatProperties(_device: VkPhysicalDevice, format: u32, _image_type: u32, _tiling: u32, _usage: u32, _flags: u32, props: *mut VkImageFormatProperties) -> i32 {
    if format_features(format) == 0 {
        return ERROR_FORMAT_NOT_SUPPORTED;
    }
    let mut c = [0u32; 2];
    unsafe {
        caps(c.as_mut_ptr());
        // WebGPU has one sample or four
        *props = VkImageFormatProperties { max_extent: VkExtent3D { width: c[1], height: c[1], depth: 1 }, max_mip_levels: 1, max_array_layers: 1, sample_counts: SAMPLE_COUNT_1_BIT | SAMPLE_COUNT_4_BIT, max_resource_size: 1 << 31 };
    }
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateDevice(_device: VkPhysicalDevice, _info: *const VkDeviceCreateInfo, _alloc: *const u8, out: *mut VkDevice) -> i32 {
    unsafe { *out = 1 };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyDevice(_device: VkDevice, _alloc: *const u8) {}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetDeviceQueue(_device: VkDevice, _family: u32, _index: u32, queue: *mut VkQueue) {
    unsafe { *queue = 1 };
}

#[unsafe(no_mangle)]
extern "C" fn vkDeviceWaitIdle(_device: VkDevice) -> i32 {
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkGetInstanceProcAddr(_instance: VkInstance, _name: *const u8) -> usize {
    0
}

// ---- memory, buffers and images -----------------------------------------------------------------------------------------

#[unsafe(no_mangle)]
unsafe extern "C" fn vkAllocateMemory(_device: VkDevice, info: *const VkMemoryAllocateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    let info = unsafe { &*info };
    let blocks = if info.memory_type_index == MEMORY_HOST { (info.allocation_size as usize).div_ceil(ALIGN) } else { 0 };
    let id = new_id();
    with(|s| s.memory.push(Memory { id: id, bytes: vec![0u128; blocks] }));
    unsafe { *out = id };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkFreeMemory(_device: VkDevice, memory: u64, _alloc: *const u8) {
    with(|s| s.memory.retain(|m| m.id != memory));
}

// The address of a piece of memory, 0 for the GPU's own.
fn address(memory: u64, offset: u64) -> usize {
    with(|s| match s.memory.iter_mut().find(|m| m.id == memory) {
        Some(m) if !m.bytes.is_empty() => m.bytes.as_mut_ptr() as usize + offset as usize,
        _ => 0,
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkMapMemory(_device: VkDevice, memory: u64, offset: u64, _size: u64, _flags: u32, data: *mut *mut u8) -> i32 {
    let at = address(memory, offset);
    if at == 0 {
        return ERROR_MEMORY_MAP_FAILED;
    }
    unsafe { *data = at as *mut u8 };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkUnmapMemory(_device: VkDevice, _memory: u64) {}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateBuffer(_device: VkDevice, info: *const VkBufferCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    let info = unsafe { &*info };
    let id = new_id();
    with(|s| s.buffers.push(Buffer { id: id, size: info.size, usage: info.usage }));
    unsafe { *out = id };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyBuffer(_device: VkDevice, buffer: u64, _alloc: *const u8) {
    with(|s| s.buffers.retain(|b| b.id != buffer));
    gone(MAKE_BUFFER, buffer);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetBufferMemoryRequirements(_device: VkDevice, buffer: u64, req: *mut VkMemoryRequirements) {
    let size = with(|s| s.buffers.iter().find(|b| b.id == buffer).map(|b| b.size).unwrap_or(0));
    unsafe { *req = VkMemoryRequirements { size: size, alignment: ALIGN as u64, memory_type_bits: (1 << MEMORY_DEVICE) | (1 << MEMORY_HOST) } };
}

// A buffer comes to be here, where it is known whether its memory is mapped.
#[unsafe(no_mangle)]
extern "C" fn vkBindBufferMemory(_device: VkDevice, buffer: u64, memory: u64, offset: u64) -> i32 {
    let at = address(memory, offset);
    let (size, usage) = with(|s| s.buffers.iter().find(|b| b.id == buffer).map(|b| (b.size, b.usage)).unwrap_or((0, 0)));
    let words = [size as u32, usage, at as u32];
    // SAFETY: the words are read before the call returns
    unsafe { make(MAKE_BUFFER, buffer as u32, words.as_ptr(), 3) };
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateImage(_device: VkDevice, info: *const VkImageCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    let info = unsafe { &*info };
    let id = made(MAKE_IMAGE, &[info.format, info.extent.width, info.extent.height, info.samples, info.usage]);
    let size = (info.extent.width as u64) * (info.extent.height as u64) * 4 * (info.samples as u64);
    with(|s| s.images.push(Image { id: id, size: size }));
    unsafe { *out = id };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyImage(_device: VkDevice, image: u64, _alloc: *const u8) {
    with(|s| s.images.retain(|i| i.id != image));
    gone(MAKE_IMAGE, image);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetImageMemoryRequirements(_device: VkDevice, image: u64, req: *mut VkMemoryRequirements) {
    let size = with(|s| s.images.iter().find(|i| i.id == image).map(|i| i.size).unwrap_or(0));
    unsafe { *req = VkMemoryRequirements { size: size, alignment: ALIGN as u64, memory_type_bits: 1 << MEMORY_DEVICE } };
}

#[unsafe(no_mangle)]
extern "C" fn vkBindImageMemory(_device: VkDevice, _image: u64, _memory: u64, _offset: u64) -> i32 {
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateImageView(_device: VkDevice, info: *const VkImageViewCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe { *out = made(MAKE_VIEW, &[(*info).image as u32]) };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyImageView(_device: VkDevice, view: u64, _alloc: *const u8) {
    gone(MAKE_VIEW, view);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateSampler(_device: VkDevice, info: *const VkSamplerCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    let i = unsafe { &*info };
    unsafe { *out = made(MAKE_SAMPLER, &[i.mag_filter, i.min_filter, i.address_mode_u, i.address_mode_v, i.compare_enable, i.compare_op]) };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroySampler(_device: VkDevice, sampler: u64, _alloc: *const u8) {
    gone(MAKE_SAMPLER, sampler);
}

// ---- passes and pipelines -----------------------------------------------------------------------------------------------

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateRenderPass(_device: VkDevice, info: *const VkRenderPassCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe {
        let info = &*info;
        let mut w: Vec<u32> = vec![info.attachment_count];
        for a in list(info.p_attachments, info.attachment_count) {
            w.extend_from_slice(&[a.format, a.samples, a.load_op, a.store_op]);
        }
        w.push(info.subpass_count);
        for s in list(info.p_subpasses, info.subpass_count) {
            w.push(s.color_attachment_count);
            let resolve = list(s.p_resolve_attachments, s.color_attachment_count);
            for (k, c) in list(s.p_color_attachments, s.color_attachment_count).iter().enumerate() {
                w.push(c.attachment);
                w.push(if k < resolve.len() { resolve[k].attachment } else { NONE });
            }
            if s.p_depth_stencil_attachment.is_null() {
                w.extend_from_slice(&[NONE, 0]);
            } else {
                let d = &*s.p_depth_stencil_attachment;
                w.extend_from_slice(&[d.attachment, if d.layout == IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL { 1 } else { 0 }]);
            }
        }
        *out = made(MAKE_PASS, &w);
    }
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyRenderPass(_device: VkDevice, pass: u64, _alloc: *const u8) {
    gone(MAKE_PASS, pass);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateFramebuffer(_device: VkDevice, info: *const VkFramebufferCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe {
        let info = &*info;
        let mut w: Vec<u32> = vec![info.width, info.height, info.attachment_count];
        for v in list(info.p_attachments, info.attachment_count) {
            w.push(*v as u32);
        }
        *out = made(MAKE_FRAMEBUFFER, &w);
    }
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyFramebuffer(_device: VkDevice, fb: u64, _alloc: *const u8) {
    gone(MAKE_FRAMEBUFFER, fb);
}

// The "SPIR-V" of this build is one word (spv_web.rs).
#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateShaderModule(_device: VkDevice, info: *const VkShaderModuleCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe { *out = made(MAKE_MODULE, &[*(*info).p_code]) };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyShaderModule(_device: VkDevice, module: u64, _alloc: *const u8) {
    gone(MAKE_MODULE, module);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreatePipelineLayout(_device: VkDevice, _info: *const VkPipelineLayoutCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe { *out = made(MAKE_LAYOUT, &[]) };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyPipelineLayout(_device: VkDevice, layout: u64, _alloc: *const u8) {
    gone(MAKE_LAYOUT, layout);
}

// MAKE_PIPELINE: vertex module, fragment module (NONE: none), pass, subpass, samples,
//   vertex bindings: count, then binding, stride, input rate of each; attributes: count, then location, binding, format, offset of each,
//   topology, cull mode, front face, depth bias on, constant, slope, clamp (floats),
//   depth test, depth write, depth compare,
//   blended attachments: count, then on, source, destination, operation (colour), the same (alpha), write mask of each.
#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateGraphicsPipelines(_device: VkDevice, _cache: u64, count: u32, infos: *const VkGraphicsPipelineCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe {
        for (n, i) in list(infos, count).iter().enumerate() {
            let mut stages = [NONE; 2];
            for s in list(i.p_stages, i.stage_count) {
                stages[if s.stage == SHADER_STAGE_VERTEX_BIT { 0 } else { 1 }] = s.module as u32;
            }
            let samples = if i.p_multisample_state.is_null() { 1 } else { (*i.p_multisample_state).rasterization_samples };
            let mut w: Vec<u32> = vec![stages[0], stages[1], i.render_pass as u32, i.subpass, samples];
            let v = &*i.p_vertex_input_state;
            w.push(v.vertex_binding_description_count);
            for b in list(v.p_vertex_binding_descriptions, v.vertex_binding_description_count) {
                w.extend_from_slice(&[b.binding, b.stride, b.input_rate]);
            }
            w.push(v.vertex_attribute_description_count);
            for a in list(v.p_vertex_attribute_descriptions, v.vertex_attribute_description_count) {
                w.extend_from_slice(&[a.location, a.binding, a.format, a.offset]);
            }
            let r = &*i.p_rasterization_state;
            w.extend_from_slice(&[(*i.p_input_assembly_state).topology, r.cull_mode, r.front_face, r.depth_bias_enable]);
            w.extend_from_slice(&[r.depth_bias_constant_factor.to_bits(), r.depth_bias_slope_factor.to_bits(), r.depth_bias_clamp.to_bits()]);
            if i.p_depth_stencil_state.is_null() {
                w.extend_from_slice(&[0, 0, COMPARE_OP_ALWAYS]);
            } else {
                let d = &*i.p_depth_stencil_state;
                w.extend_from_slice(&[d.depth_test_enable, d.depth_write_enable, d.depth_compare_op]);
            }
            if i.p_color_blend_state.is_null() {
                w.push(0);
            } else {
                let b = &*i.p_color_blend_state;
                w.push(b.attachment_count);
                for a in list(b.p_attachments, b.attachment_count) {
                    w.extend_from_slice(&[a.blend_enable, a.src_color_blend_factor, a.dst_color_blend_factor, a.color_blend_op, a.src_alpha_blend_factor, a.dst_alpha_blend_factor, a.alpha_blend_op, a.color_write_mask]);
                }
            }
            *out.add(n) = made(MAKE_PIPELINE, &w);
        }
    }
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyPipeline(_device: VkDevice, pipeline: u64, _alloc: *const u8) {
    gone(MAKE_PIPELINE, pipeline);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateComputePipelines(_device: VkDevice, _cache: u64, count: u32, infos: *const VkComputePipelineCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe {
        for (n, i) in list(infos, count).iter().enumerate() {
            *out.add(n) = made(MAKE_COMPUTE, &[i.stage.module as u32]);
        }
    }
    SUCCESS
}

// ---- descriptor sets ----------------------------------------------------------------------------------------------------

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateDescriptorSetLayout(_device: VkDevice, _info: *const VkDescriptorSetLayoutCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe { *out = new_id() };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyDescriptorSetLayout(_device: VkDevice, _layout: u64, _alloc: *const u8) {}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateDescriptorPool(_device: VkDevice, _info: *const VkDescriptorPoolCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe { *out = new_id() };
    SUCCESS
}

// Its sets go with it.
#[unsafe(no_mangle)]
extern "C" fn vkDestroyDescriptorPool(_device: VkDevice, pool: u64, _alloc: *const u8) {
    let sets: Vec<(u64, u64)> = with(|s| s.sets.iter().copied().filter(|x| x.0 == pool).collect());
    with(|s| s.sets.retain(|x| x.0 != pool));
    for x in sets {
        gone(MAKE_SET, x.1);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkAllocateDescriptorSets(_device: VkDevice, info: *const VkDescriptorSetAllocateInfo, out: *mut u64) -> i32 {
    unsafe {
        for n in 0..(*info).descriptor_set_count as usize {
            let set = made(MAKE_SET, &[]);
            with(|s| s.sets.push(((*info).descriptor_pool, set)));
            *out.add(n) = set;
        }
    }
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkUpdateDescriptorSets(_device: VkDevice, write_count: u32, writes: *const VkWriteDescriptorSet, _copy_count: u32, _copies: *const u8) {
    unsafe {
        for w in list(writes, write_count) {
            for k in 0..w.descriptor_count {
                let words = if w.p_image_info.is_null() {
                    let b = &*w.p_buffer_info.add(k as usize);
                    [w.dst_binding + k, w.descriptor_type, b.buffer as u32, b.offset as u32, if b.range == WHOLE_SIZE { 0 } else { b.range as u32 }]
                } else {
                    let i = &*w.p_image_info.add(k as usize);
                    [w.dst_binding + k, w.descriptor_type, i.sampler as u32, i.image_view as u32, 0]
                };
                make(WRITE_SET, w.dst_set as u32, words.as_ptr(), 5);
            }
        }
    }
}

// ---- command buffers ----------------------------------------------------------------------------------------------------

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateCommandPool(_device: VkDevice, _info: *const VkCommandPoolCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe { *out = new_id() };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyCommandPool(_device: VkDevice, _pool: u64, _alloc: *const u8) {}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkAllocateCommandBuffers(_device: VkDevice, info: *const VkCommandBufferAllocateInfo, out: *mut VkCommandBuffer) -> i32 {
    unsafe {
        for n in 0..(*info).command_buffer_count as usize {
            *out.add(n) = with(|s| {
                s.commands.push(Vec::new());
                s.pushes.push(0);
                s.commands.len()
            });
        }
    }
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkFreeCommandBuffers(_device: VkDevice, _pool: u64, _count: u32, _buffers: *const VkCommandBuffer) {}

#[unsafe(no_mangle)]
extern "C" fn vkBeginCommandBuffer(cmd: VkCommandBuffer, _info: *const VkCommandBufferBeginInfo) -> i32 {
    vkResetCommandBuffer(cmd, 0)
}

#[unsafe(no_mangle)]
extern "C" fn vkEndCommandBuffer(_cmd: VkCommandBuffer) -> i32 {
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkResetCommandBuffer(cmd: VkCommandBuffer, _flags: u32) -> i32 {
    with(|s| {
        s.commands[cmd - 1].clear();
        s.pushes[cmd - 1] = 0;
    });
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkQueueSubmit(_queue: VkQueue, count: u32, submits: *const VkSubmitInfo, _fence: u64) -> i32 {
    unsafe {
        for info in list(submits, count) {
            // out of the state for the call: nothing it runs comes back here, but nothing has to rely on that
            let (words, pushes) = with(|s| {
                let mut words = std::mem::take(&mut s.words);
                words.clear();
                let mut pushes = 0;
                for c in list(info.p_command_buffers, info.command_buffer_count) {
                    words.extend_from_slice(&s.commands[*c - 1]);
                    pushes += s.pushes[*c - 1];
                }
                (words, pushes)
            });
            submit(words.as_ptr(), words.len() as u32, pushes);
            with(|s| s.words = words);
        }
    }
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateFence(_device: VkDevice, _info: *const VkFenceCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe { *out = new_id() };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyFence(_device: VkDevice, _fence: u64, _alloc: *const u8) {}

#[unsafe(no_mangle)]
extern "C" fn vkResetFences(_device: VkDevice, _count: u32, _fences: *const u64) -> i32 {
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkWaitForFences(_device: VkDevice, _count: u32, _fences: *const u64, _wait_all: u32, _timeout: u64) -> i32 {
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateSemaphore(_device: VkDevice, _info: *const VkSemaphoreCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe { *out = new_id() };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroySemaphore(_device: VkDevice, _semaphore: u64, _alloc: *const u8) {}

// ---- commands -----------------------------------------------------------------------------------------------------------

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdBeginRenderPass(cmd: VkCommandBuffer, info: *const VkRenderPassBeginInfo, _contents: u32) {
    unsafe {
        let i = &*info;
        record(cmd, OP_BEGIN_PASS, &[i.render_pass as u32, i.framebuffer as u32, i.clear_value_count]);
        with(|s| {
            for c in list(i.p_clear_values, i.clear_value_count) {
                s.commands[cmd - 1].extend(c.v.iter().map(|x| x.to_bits()));
            }
        });
    }
}

#[unsafe(no_mangle)]
extern "C" fn vkCmdNextSubpass(cmd: VkCommandBuffer, _contents: u32) {
    record(cmd, OP_NEXT_SUBPASS, &[]);
}

#[unsafe(no_mangle)]
extern "C" fn vkCmdEndRenderPass(cmd: VkCommandBuffer) {
    record(cmd, OP_END_PASS, &[]);
}

#[unsafe(no_mangle)]
extern "C" fn vkCmdBindPipeline(cmd: VkCommandBuffer, _bind_point: u32, pipeline: u64) {
    record(cmd, OP_PIPELINE, &[pipeline as u32]);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdSetViewport(cmd: VkCommandBuffer, _first: u32, _count: u32, viewports: *const VkViewport) {
    let v = unsafe { &*viewports };
    record(cmd, OP_VIEWPORT, &[v.x.to_bits(), v.y.to_bits(), v.width.to_bits(), v.height.to_bits(), v.min_depth.to_bits(), v.max_depth.to_bits()]);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdSetScissor(cmd: VkCommandBuffer, _first: u32, _count: u32, scissors: *const VkRect2D) {
    let r = unsafe { &*scissors };
    record(cmd, OP_SCISSOR, &[r.offset.x as u32, r.offset.y as u32, r.extent.width, r.extent.height]);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdSetBlendConstants(cmd: VkCommandBuffer, constants: *const f32) {
    let c = unsafe { list(constants, 4) };
    record(cmd, OP_BLEND, &[c[0].to_bits(), c[1].to_bits(), c[2].to_bits(), c[3].to_bits()]);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdBindVertexBuffers(cmd: VkCommandBuffer, first: u32, count: u32, buffers: *const u64, offsets: *const u64) {
    unsafe {
        let (b, o) = (list(buffers, count), list(offsets, count));
        record(cmd, OP_VERTEX_BUFFERS, &[first, count]);
        with(|s| {
            for k in 0..b.len() {
                s.commands[cmd - 1].extend_from_slice(&[b[k] as u32, o[k] as u32]);
            }
        });
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdPushConstants(cmd: VkCommandBuffer, _layout: u64, _stages: u32, offset: u32, size: u32, data: *const u8) {
    record(cmd, OP_PUSH, &[offset / 4, size / 4]);
    with(|s| {
        s.pushes[cmd - 1] += 1;
        let c = &mut s.commands[cmd - 1];
        for k in 0..(size / 4) as usize {
            // SAFETY: `data` has `size` bytes
            c.push(unsafe { (data.add(k * 4) as *const u32).read_unaligned() });
        }
    });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdBindDescriptorSets(cmd: VkCommandBuffer, _bind_point: u32, _layout: u64, first_set: u32, count: u32, sets: *const u64, _dynamic_count: u32, _dynamic_offsets: *const u32) {
    unsafe {
        record(cmd, OP_SETS, &[first_set, count]);
        with(|s| {
            for id in list(sets, count) {
                s.commands[cmd - 1].push(*id as u32);
            }
        });
    }
}

#[unsafe(no_mangle)]
extern "C" fn vkCmdBindIndexBuffer(cmd: VkCommandBuffer, buffer: u64, offset: u64, _index_type: u32) {
    record(cmd, OP_INDEX_BUFFER, &[buffer as u32, offset as u32]); // (the renderer has 32-bit indices only)
}

#[unsafe(no_mangle)]
extern "C" fn vkCmdDraw(cmd: VkCommandBuffer, vertex_count: u32, instance_count: u32, first_vertex: u32, first_instance: u32) {
    record(cmd, OP_DRAW, &[vertex_count, instance_count, first_vertex, first_instance]);
}

#[unsafe(no_mangle)]
extern "C" fn vkCmdDrawIndexed(cmd: VkCommandBuffer, index_count: u32, instance_count: u32, first_index: u32, vertex_offset: i32, first_instance: u32) {
    record(cmd, OP_DRAW_INDEXED, &[index_count, instance_count, first_index, vertex_offset as u32, first_instance]);
}

// Timestamps: the queue says it has none (timestamp_valid_bits), so marks.rs never makes a pool and none of these is reached.
#[unsafe(no_mangle)]
extern "C" fn vkCreateQueryPool(_device: VkDevice, _info: *const VkQueryPoolCreateInfo, _alloc: *const u8, _out: *mut u64) -> i32 {
    ERROR_FEATURE_NOT_PRESENT
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyQueryPool(_device: VkDevice, _pool: u64, _alloc: *const u8) {}

#[unsafe(no_mangle)]
extern "C" fn vkGetQueryPoolResults(_device: VkDevice, _pool: u64, _first: u32, _count: u32, _bytes: usize, _out: *mut u64, _stride: u64, _flags: u32) -> i32 {
    NOT_READY
}

#[unsafe(no_mangle)]
extern "C" fn vkCmdResetQueryPool(_cmd: VkCommandBuffer, _pool: u64, _first: u32, _count: u32) {}

#[unsafe(no_mangle)]
extern "C" fn vkCmdWriteTimestamp(_cmd: VkCommandBuffer, _stage: u32, _pool: u64, _query: u32) {}

#[unsafe(no_mangle)]
extern "C" fn vkCmdDispatch(cmd: VkCommandBuffer, x: u32, y: u32, z: u32) {
    record(cmd, OP_DISPATCH, &[x, y, z]);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdCopyBuffer(cmd: VkCommandBuffer, src: u64, dst: u64, count: u32, regions: *const VkBufferCopy) {
    for r in unsafe { list(regions, count) } {
        record(cmd, OP_COPY_BUFFER, &[src as u32, dst as u32, r.src_offset as u32, r.dst_offset as u32, r.size as u32]);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdCopyBufferToImage(cmd: VkCommandBuffer, src: u64, dst: u64, _layout: u32, count: u32, regions: *const VkBufferImageCopy) {
    for r in unsafe { list(regions, count) } {
        record(cmd, OP_COPY_TO_IMAGE, &[src as u32, dst as u32, r.buffer_offset as u32, r.buffer_row_length, r.image_offset.x as u32, r.image_offset.y as u32, r.image_extent.width, r.image_extent.height]);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdCopyImageToBuffer(cmd: VkCommandBuffer, image: u64, _layout: u32, _buffer: u64, count: u32, regions: *const VkBufferImageCopy) {
    for r in unsafe { list(regions, count) } {
        record(cmd, OP_READ, &[image as u32, r.image_extent.width, r.image_extent.height]);
    }
}

#[unsafe(no_mangle)]
extern "C" fn vkCmdPipelineBarrier(_cmd: VkCommandBuffer, _src_stage: u32, _dst_stage: u32, _flags: u32, _memory_count: u32, _memory: *const u8, _buffer_count: u32, _buffers: *const VkBufferMemoryBarrier, _image_count: u32, _images: *const VkImageMemoryBarrier) {}

// (the whole of the source: the renderer only blits its finished picture to the canvas)
#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdBlitImage(cmd: VkCommandBuffer, src: u64, _src_layout: u32, dst: u64, _dst_layout: u32, count: u32, regions: *const VkImageBlit, filter: u32) {
    for r in unsafe { list(regions, count) } {
        let d = &r.dst_offsets;
        record(cmd, OP_BLIT, &[src as u32, dst as u32, d[0].x as u32, d[0].y as u32, d[1].x as u32, d[1].y as u32, filter]);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCmdClearColorImage(cmd: VkCommandBuffer, image: u64, _layout: u32, color: *const VkClearValue, _range_count: u32, _ranges: *const VkImageSubresourceRange) {
    let c = unsafe { (*color).v };
    record(cmd, OP_CLEAR, &[image as u32, c[0].to_bits(), c[1].to_bits(), c[2].to_bits(), c[3].to_bits()]);
}

#[unsafe(no_mangle)]
extern "C" fn vkCmdClearAttachments(_cmd: VkCommandBuffer, _attachment_count: u32, _attachments: *const VkClearAttachment, _rect_count: u32, _rects: *const VkClearRect) {}

// ---- the canvas as a surface --------------------------------------------------------------------------------------------

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateXcbSurfaceKHR(_instance: VkInstance, _info: *const VkXcbSurfaceCreateInfoKHR, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe { *out = new_id() };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroySurfaceKHR(_instance: VkInstance, _surface: u64, _alloc: *const u8) {}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetPhysicalDeviceSurfaceSupportKHR(_device: VkPhysicalDevice, _family: u32, _surface: u64, supported: *mut u32) -> i32 {
    unsafe { *supported = TRUE };
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetPhysicalDeviceSurfaceCapabilitiesKHR(_device: VkPhysicalDevice, _surface: u64, out: *mut VkSurfaceCapabilitiesKHR) -> i32 {
    let mut size = [0u32; 2];
    unsafe {
        canvas(size.as_mut_ptr());
        let extent = VkExtent2D { width: size[0], height: size[1] };
        *out = VkSurfaceCapabilitiesKHR {
            min_image_count: 1,
            max_image_count: 1,
            current_extent: extent,
            min_image_extent: VkExtent2D { width: 1, height: 1 },
            max_image_extent: VkExtent2D { width: 8192, height: 8192 },
            max_image_array_layers: 1,
            supported_transforms: SURFACE_TRANSFORM_IDENTITY_BIT_KHR,
            current_transform: SURFACE_TRANSFORM_IDENTITY_BIT_KHR,
            supported_composite_alpha: COMPOSITE_ALPHA_OPAQUE_BIT_KHR,
            supported_usage_flags: IMAGE_USAGE_TRANSFER_DST_BIT | IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
        };
    }
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetPhysicalDeviceSurfaceFormatsKHR(_device: VkPhysicalDevice, _surface: u64, count: *mut u32, formats: *mut VkSurfaceFormatKHR) -> i32 {
    unsafe {
        *count = 1;
        if !formats.is_null() {
            *formats = VkSurfaceFormatKHR { format: FORMAT_B8G8R8A8_UNORM, color_space: COLOR_SPACE_SRGB_NONLINEAR_KHR };
        }
    }
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetPhysicalDeviceSurfacePresentModesKHR(_device: VkPhysicalDevice, _surface: u64, count: *mut u32, modes: *mut u32) -> i32 {
    unsafe {
        *count = 1;
        if !modes.is_null() {
            *modes = PRESENT_MODE_FIFO_KHR;
        }
    }
    SUCCESS
}

// The swapchain and its one image are the same object: whatever the canvas shows next.
#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreateSwapchainKHR(_device: VkDevice, info: *const VkSwapchainCreateInfoKHR, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe { *out = made(MAKE_CANVAS_IMAGE, &[(*info).image_extent.width, (*info).image_extent.height]) };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroySwapchainKHR(_device: VkDevice, swapchain: u64, _alloc: *const u8) {
    gone(MAKE_CANVAS_IMAGE, swapchain);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetSwapchainImagesKHR(_device: VkDevice, swapchain: u64, count: *mut u32, images: *mut u64) -> i32 {
    unsafe {
        *count = 1;
        if !images.is_null() {
            *images = swapchain;
        }
    }
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkAcquireNextImageKHR(_device: VkDevice, _swapchain: u64, _timeout: u64, _semaphore: u64, _fence: u64, index: *mut u32) -> i32 {
    unsafe { *index = 0 };
    SUCCESS
}

// The browser shows the canvas when the frame's step returns to it.
#[unsafe(no_mangle)]
extern "C" fn vkQueuePresentKHR(_queue: VkQueue, _info: *const VkPresentInfoKHR) -> i32 {
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkCreatePipelineCache(_device: VkDevice, _info: *const VkPipelineCacheCreateInfo, _alloc: *const u8, out: *mut u64) -> i32 {
    unsafe { *out = 0 };
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn vkDestroyPipelineCache(_device: VkDevice, _cache: u64, _alloc: *const u8) {}

#[unsafe(no_mangle)]
unsafe extern "C" fn vkGetPipelineCacheData(_device: VkDevice, _cache: u64, size: *mut usize, _data: *mut u8) -> i32 {
    unsafe { *size = 0 };
    SUCCESS
}
