// fangvk::compute - compute shaders and the storage buffers they work on, and a graphics pipeline that draws from such a buffer
// (one instance per record). The state is a field of the Gpu (`gpu.compute`); it creates nothing until it is asked, so a program
// that never does records the same frames as before.
//
//   storage_create   a device-local buffer that a compute shader reads and writes and a draw can take per-instance data from
//   pass_create      a compute pipeline from a SPIR-V module whose set 0 holds `buffers` storage buffers (bindings 0, 1, ...) and
//                    whose push-constant block is `push_bytes` long
//   bind_create      one choice of buffers for a pass (a ping-pong pair is two of these)
//   dispatch         queues groups of a pass with its push constants; `barrier` queues a wait for the writes before it. Gpu::begin_frame
//                    records the queue into the frame's command buffer before the render pass, with a barrier in front (the writes of
//                    earlier frames) and one behind (vertex input waits for the compute writes)
//   drawer_create    a graphics pipeline with one per-instance vertex binding and the scenery's push constants; drawn with
//                    Gpu::draw_instances, which reads a storage buffer as that binding
//
// Dispatches between two barriers may run at the same time and in any order: they must not depend on each other. Everything is
// destroyed with the Gpu.

use crate::sys::*;

pub type BufferId = usize;
pub type PassId = usize;
pub type BindId = usize;
pub type DrawerId = usize;

const PUSH_MAX: usize = 128; // the least every device allows
const MAX_BINDINGS: usize = 8;
const MAX_BINDS: u32 = 32; // descriptor sets the pool holds

// The handles of the Gpu that this module needs; they do not change while the Gpu lives.
#[derive(Clone, Copy)]
pub struct Device {
    pub device: VkDevice,
    pub phys: VkPhysicalDevice,
    pub family: u32,
    pub memory: VkPhysicalDeviceMemoryProperties,
    pub render_pass: u64,
    pub layout: u64, // the scenery's pipeline layout (128 bytes of push constants for the vertex and fragment stages)
    pub samples: u32,
    pub push_limit: u32,
    pub pipeline_cache: u64,
}

#[derive(Clone, Copy)]
struct Storage {
    buffer: u64,
    memory: u64,
    bytes: u64,
}

#[derive(Clone, Copy)]
struct Pass {
    module: u64,
    set_layout: u64,
    layout: u64,
    pipeline: u64,
    buffers: usize,
    push_bytes: usize,
}

#[derive(Clone, Copy)]
struct Bind {
    pass: usize,
    set: u64,
}

#[derive(Clone, Copy)]
struct Drawer {
    modules: [u64; 2],
    pipeline: u64,
}

// One queued command: a dispatch, or (groups 0) a barrier between dispatches.
#[derive(Clone, Copy)]
struct Queued {
    bind: usize,
    groups: u32,
    push: [u8; PUSH_MAX],
}

pub struct Compute {
    dev: Option<Device>,
    max_groups: u32,      // maxComputeWorkGroupCount[0]
    max_invocations: u32, // maxComputeWorkGroupInvocations
    max_local: u32,       // maxComputeWorkGroupSize[0]
    has_compute: bool,    // the Gpu's queue family runs compute
    checked: bool,        // the three limits and the queue family have been read
    buffers: Vec<Storage>,
    passes: Vec<Pass>,
    binds: Vec<Bind>,
    drawers: Vec<Drawer>,
    pool: u64,
    queue: Vec<Queued>,
}

fn null<T>() -> *const T {
    std::ptr::null()
}

fn check(what: &str, r: i32) -> Result<(), String> {
    if r == SUCCESS {
        return Ok(());
    }
    Err(format!("{} failed: {} ({})", what, result_name(r), r))
}

fn shader_module(device: VkDevice, words: &[u32]) -> Result<u64, String> {
    let info = VkShaderModuleCreateInfo { s_type: STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, p_next: null(), flags: 0, code_size: words.len() * 4, p_code: words.as_ptr() };
    let mut m: u64 = 0;
    // SAFETY: `words` is a whole SPIR-V module and outlives the call
    let r = unsafe { vkCreateShaderModule(device, &info, null(), &mut m) };
    check("vkCreateShaderModule", r)?;
    Ok(m)
}

// A global memory barrier, outside a render pass.
pub(crate) fn barrier(cmd: VkCommandBuffer, src_stage: u32, dst_stage: u32, src_access: u32, dst_access: u32) {
    let b = VkMemoryBarrier { s_type: STRUCTURE_TYPE_MEMORY_BARRIER, p_next: null(), src_access_mask: src_access, dst_access_mask: dst_access };
    // SAFETY: the command buffer is recording, outside a render pass; `b` outlives the call
    unsafe { vkCmdPipelineBarrier(cmd, src_stage, dst_stage, 0, 1, &b as *const VkMemoryBarrier as *const u8, 0, std::ptr::null(), 0, std::ptr::null()) };
}

impl Compute {
    pub fn new() -> Compute {
        Compute { dev: None, max_groups: 0, max_invocations: 0, max_local: 0, has_compute: false, checked: false, buffers: Vec::new(), passes: Vec::new(), binds: Vec::new(), drawers: Vec::new(), pool: 0, queue: Vec::new() }
    }

    // The Gpu calls this once it has made its device, render pass and layout.
    pub fn attach(&mut self, dev: Device) {
        self.dev = Some(dev);
    }

    fn device(&self) -> Result<Device, String> {
        match self.dev {
            Some(d) => Ok(d),
            None => Err("fangvk: compute used before the device exists".to_string()),
        }
    }

    // Reads, once, the compute limits of the device and whether the queue family runs compute.
    fn check_limits(&mut self, d: &Device) -> Result<(), String> {
        if !self.checked {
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
            unsafe { vkGetPhysicalDeviceProperties(d.phys, &mut p) };
            let base = &p.limits as *const VkPhysicalDeviceLimits as *const u8;
            // SAFETY: the three offsets lie inside the limits struct (tools/check-vk-layout.sh compares them with the header), and
            // each is a multiple of 4
            unsafe {
                self.max_groups = *(base.add(LIMITS_COMPUTE_WORK_GROUP_COUNT_AT) as *const u32);
                self.max_invocations = *(base.add(LIMITS_COMPUTE_WORK_GROUP_INVOCATIONS_AT) as *const u32);
                self.max_local = *(base.add(LIMITS_COMPUTE_WORK_GROUP_SIZE_AT) as *const u32);
            }
            let mut n: u32 = 0;
            // SAFETY: a null array asks only for the count
            unsafe { vkGetPhysicalDeviceQueueFamilyProperties(d.phys, &mut n, std::ptr::null_mut()) };
            let zero = VkQueueFamilyProperties { queue_flags: 0, queue_count: 0, timestamp_valid_bits: 0, min_image_transfer_granularity: VkExtent3D { width: 0, height: 0, depth: 0 } };
            let mut fams: Vec<VkQueueFamilyProperties> = vec![zero; n as usize];
            // SAFETY: `fams` has room for `n` entries
            unsafe { vkGetPhysicalDeviceQueueFamilyProperties(d.phys, &mut n, fams.as_mut_ptr()) };
            self.has_compute = (d.family as usize) < fams.len() && fams[d.family as usize].queue_flags & QUEUE_COMPUTE_BIT != 0;
            self.checked = true;
        }
        if !self.has_compute {
            return Err("the graphics queue family of this device does not run compute shaders".to_string());
        }
        Ok(())
    }

    // The largest number of groups one dispatch may have, and the largest local size (x) of a shader (0 before the first pass_create).
    pub fn limits(&self) -> (u32, u32) {
        (self.max_groups, self.max_local.min(self.max_invocations))
    }

    // A buffer of `bytes` bytes in device-local memory, usable as a storage buffer and as a vertex buffer. Its content is undefined
    // until a shader writes it.
    pub fn storage_create(&mut self, bytes: u64) -> Result<BufferId, String> {
        let d = self.device()?;
        if bytes == 0 {
            return Err("storage_create: an empty buffer".to_string());
        }
        let info = VkBufferCreateInfo { s_type: STRUCTURE_TYPE_BUFFER_CREATE_INFO, p_next: null(), flags: 0, size: bytes, usage: BUFFER_USAGE_STORAGE_BUFFER_BIT | BUFFER_USAGE_VERTEX_BUFFER_BIT, sharing_mode: SHARING_MODE_EXCLUSIVE, queue_family_index_count: 0, p_queue_family_indices: null() };
        let mut buffer: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateBuffer(d.device, &info, null(), &mut buffer) };
        check("vkCreateBuffer", r)?;
        let mut req = VkMemoryRequirements { size: 0, alignment: 0, memory_type_bits: 0 };
        // SAFETY: the buffer was just created
        unsafe { vkGetBufferMemoryRequirements(d.device, buffer, &mut req) };
        // a device-local type if the buffer may use one, else any it may
        let mut ty: Option<u32> = None;
        for pass in 0..2 {
            let want = if pass == 0 { MEMORY_PROPERTY_DEVICE_LOCAL_BIT } else { 0 };
            for i in 0..(d.memory.memory_type_count as usize).min(32) {
                if ty.is_none() && req.memory_type_bits & (1u32 << (i as u32)) != 0 && d.memory.memory_types[i].property_flags & want == want {
                    ty = Some(i as u32);
                }
            }
        }
        let mut memory: u64 = 0;
        let mut r = ERROR_OUT_OF_DEVICE_MEMORY;
        if let Some(t) = ty {
            let ainfo = VkMemoryAllocateInfo { s_type: STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, p_next: null(), allocation_size: req.size, memory_type_index: t };
            // SAFETY: valid device and info
            r = unsafe { vkAllocateMemory(d.device, &ainfo, null(), &mut memory) };
        }
        if r == SUCCESS {
            // SAFETY: the memory is big enough (from the requirements) and offset 0 is aligned
            r = unsafe { vkBindBufferMemory(d.device, buffer, memory, 0) };
        }
        if r != SUCCESS {
            // SAFETY: neither is used; a zero memory handle is a no-op
            unsafe {
                vkDestroyBuffer(d.device, buffer, null());
                vkFreeMemory(d.device, memory, null());
            }
            check("storage_create", r)?;
        }
        self.buffers.push(Storage { buffer: buffer, memory: memory, bytes: bytes });
        Ok(self.buffers.len() - 1)
    }

    // The buffer handle and its size, for the draw that reads it.
    pub fn buffer(&self, id: BufferId) -> Option<(u64, u64)> {
        if id >= self.buffers.len() {
            return None;
        }
        Some((self.buffers[id].buffer, self.buffers[id].bytes))
    }

    // A compute pipeline: `spirv` with entry point "main" and local size `local_x` (x; 1 in y and z), `buffers` storage buffers in
    // set 0, a push-constant block of `push_bytes` bytes. Refused if the device's limits do not allow it.
    pub fn pass_create(&mut self, spirv: &[u32], buffers: usize, push_bytes: usize, local_x: u32) -> Result<PassId, String> {
        let d = self.device()?;
        self.check_limits(&d)?;
        if buffers == 0 || buffers > MAX_BINDINGS {
            return Err(format!("pass_create: {} buffers (1 to {})", buffers, MAX_BINDINGS));
        }
        if push_bytes > PUSH_MAX || (push_bytes as u32) > d.push_limit || push_bytes % 4 != 0 {
            return Err(format!("pass_create: a push-constant block of {} bytes", push_bytes));
        }
        let (_groups, most) = self.limits();
        if local_x == 0 || local_x > most {
            return Err(format!("pass_create: local size {} (the device allows {})", local_x, most));
        }
        // stored as it is made, so that a failure half way is cleaned up with the rest
        self.passes.push(Pass { module: 0, set_layout: 0, layout: 0, pipeline: 0, buffers: buffers, push_bytes: push_bytes });
        let id = self.passes.len() - 1;
        self.passes[id].module = shader_module(d.device, spirv)?;
        let mut bindings = [VkDescriptorSetLayoutBinding { binding: 0, descriptor_type: DESCRIPTOR_TYPE_STORAGE_BUFFER, descriptor_count: 1, stage_flags: SHADER_STAGE_COMPUTE_BIT, p_immutable_samplers: null() }; MAX_BINDINGS];
        for i in 0..MAX_BINDINGS {
            bindings[i].binding = i as u32;
        }
        let sl = VkDescriptorSetLayoutCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, p_next: null(), flags: 0, binding_count: buffers as u32, p_bindings: bindings.as_ptr() };
        let mut set_layout: u64 = 0;
        // SAFETY: valid device; `bindings` outlives the call
        let r = unsafe { vkCreateDescriptorSetLayout(d.device, &sl, null(), &mut set_layout) };
        check("vkCreateDescriptorSetLayout", r)?;
        self.passes[id].set_layout = set_layout;
        let range = VkPushConstantRange { stage_flags: SHADER_STAGE_COMPUTE_BIT, offset: 0, size: push_bytes as u32 };
        let sets: [u64; 1] = [set_layout];
        let linfo = VkPipelineLayoutCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            p_next: null(),
            flags: 0,
            set_layout_count: 1,
            p_set_layouts: sets.as_ptr(),
            push_constant_range_count: if push_bytes > 0 { 1 } else { 0 },
            p_push_constant_ranges: &range,
        };
        let mut layout: u64 = 0;
        // SAFETY: valid device; `linfo`, `sets` and `range` outlive the call
        let r = unsafe { vkCreatePipelineLayout(d.device, &linfo, null(), &mut layout) };
        check("vkCreatePipelineLayout", r)?;
        self.passes[id].layout = layout;
        let info = VkComputePipelineCreateInfo {
            s_type: STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            stage: VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_COMPUTE_BIT, module: self.passes[id].module, p_name: b"main\0".as_ptr(), p_specialization_info: null() },
            layout: layout,
            base_pipeline_handle: 0,
            base_pipeline_index: -1,
        };
        let mut pipeline: u64 = 0;
        // SAFETY: the info and what it points to live until the call returns
        let r = unsafe { vkCreateComputePipelines(d.device, d.pipeline_cache, 1, &info, null(), &mut pipeline) };
        self.passes[id].pipeline = pipeline;
        check("vkCreateComputePipelines", r)?;
        Ok(id)
    }

    // A descriptor set of `pass` holding these buffers, in binding order. Made once per choice of buffers, never changed.
    pub fn bind_create(&mut self, pass: PassId, buffers: &[BufferId]) -> Result<BindId, String> {
        let d = self.device()?;
        if pass >= self.passes.len() || buffers.len() != self.passes[pass].buffers {
            return Err("bind_create: no such pass, or the wrong number of buffers".to_string());
        }
        for i in 0..buffers.len() {
            if buffers[i] >= self.buffers.len() {
                return Err("bind_create: no such buffer".to_string());
            }
        }
        if self.pool == 0 {
            let size = VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_STORAGE_BUFFER, descriptor_count: MAX_BINDS * (MAX_BINDINGS as u32) };
            let pinfo = VkDescriptorPoolCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, p_next: null(), flags: 0, max_sets: MAX_BINDS, pool_size_count: 1, p_pool_sizes: &size };
            let mut pool: u64 = 0;
            // SAFETY: valid device; `pinfo` and `size` outlive the call
            let r = unsafe { vkCreateDescriptorPool(d.device, &pinfo, null(), &mut pool) };
            check("vkCreateDescriptorPool", r)?;
            self.pool = pool;
        }
        let layouts: [u64; 1] = [self.passes[pass].set_layout];
        let ainfo = VkDescriptorSetAllocateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, p_next: null(), descriptor_pool: self.pool, descriptor_set_count: 1, p_set_layouts: layouts.as_ptr() };
        let mut set: u64 = 0;
        // SAFETY: valid device and pool, `layouts` outlives the call
        let r = unsafe { vkAllocateDescriptorSets(d.device, &ainfo, &mut set) };
        check("vkAllocateDescriptorSets", r)?;
        for i in 0..buffers.len() {
            let b = self.buffers[buffers[i]];
            let binfo = VkDescriptorBufferInfo { buffer: b.buffer, offset: 0, range: b.bytes };
            let write = VkWriteDescriptorSet {
                s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                p_next: null(),
                dst_set: set,
                dst_binding: i as u32,
                dst_array_element: 0,
                descriptor_count: 1,
                descriptor_type: DESCRIPTOR_TYPE_STORAGE_BUFFER,
                p_image_info: null(),
                p_buffer_info: &binfo,
                p_texel_buffer_view: null(),
            };
            // SAFETY: the set was just allocated, so nothing uses it; `write` and `binfo` outlive the call
            unsafe { vkUpdateDescriptorSets(d.device, 1, &write, 0, null()) };
        }
        self.binds.push(Bind { pass: pass, set: set });
        Ok(self.binds.len() - 1)
    }

    // Queues `groups` work groups (in x) of the bind's pass with these push constants, for the next frame.
    pub fn dispatch(&mut self, bind: BindId, push: &[u8], groups: u32) -> Result<(), String> {
        if bind >= self.binds.len() || push.len() != self.passes[self.binds[bind].pass].push_bytes {
            return Err("dispatch: no such bind, or push constants of the wrong size".to_string());
        }
        if groups == 0 {
            return Ok(());
        }
        if groups > self.max_groups {
            return Err(format!("dispatch: {} work groups (the device allows {})", groups, self.max_groups));
        }
        let mut q = Queued { bind: bind, groups: groups, push: [0u8; PUSH_MAX] };
        for i in 0..push.len() {
            q.push[i] = push[i];
        }
        self.queue.push(q);
        Ok(())
    }

    // Queues a barrier: the dispatches after it see what the ones before it wrote.
    pub fn barrier(&mut self) {
        self.queue.push(Queued { bind: 0, groups: 0, push: [0u8; PUSH_MAX] });
    }

    // Records the queue into `cmd` (recording, outside a render pass) and empties it. Nothing queued: nothing recorded.
    pub fn record(&mut self, cmd: VkCommandBuffer) {
        if self.queue.is_empty() {
            return;
        }
        // earlier frames' compute writes must be done and visible, and their vertex reads over, before these writes
        barrier(cmd, PIPELINE_STAGE_COMPUTE_SHADER_BIT | PIPELINE_STAGE_VERTEX_INPUT_BIT, PIPELINE_STAGE_COMPUTE_SHADER_BIT, ACCESS_SHADER_WRITE_BIT, ACCESS_SHADER_READ_BIT | ACCESS_SHADER_WRITE_BIT);
        for i in 0..self.queue.len() {
            let q = self.queue[i];
            if q.groups == 0 {
                barrier(cmd, PIPELINE_STAGE_COMPUTE_SHADER_BIT, PIPELINE_STAGE_COMPUTE_SHADER_BIT, ACCESS_SHADER_WRITE_BIT, ACCESS_SHADER_READ_BIT | ACCESS_SHADER_WRITE_BIT);
                continue;
            }
            let b = self.binds[q.bind];
            let p = self.passes[b.pass];
            let sets: [u64; 1] = [b.set];
            // SAFETY: recording; the set belongs to the pass's layout and holds live buffers; `push` has `push_bytes` bytes
            unsafe {
                vkCmdBindPipeline(cmd, PIPELINE_BIND_POINT_COMPUTE, p.pipeline);
                vkCmdBindDescriptorSets(cmd, PIPELINE_BIND_POINT_COMPUTE, p.layout, 0, 1, sets.as_ptr(), 0, std::ptr::null());
                if p.push_bytes > 0 {
                    vkCmdPushConstants(cmd, p.layout, SHADER_STAGE_COMPUTE_BIT, 0, p.push_bytes as u32, q.push.as_ptr());
                }
                vkCmdDispatch(cmd, q.groups, 1, 1);
            }
        }
        barrier(cmd, PIPELINE_STAGE_COMPUTE_SHADER_BIT, PIPELINE_STAGE_VERTEX_INPUT_BIT, ACCESS_SHADER_WRITE_BIT, ACCESS_VERTEX_ATTRIBUTE_READ_BIT);
        self.queue.clear();
    }

    // A graphics pipeline that draws from one per-instance vertex binding: `stride` bytes a record, `attributes` (their binding is
    // 0) in it. The vertex stage makes the shape from gl_VertexIndex. The push constants are the scenery's (see Gpu::draw_instances),
    // depth is tested and written (reversed, as everywhere), nothing is culled by winding and nothing blended.
    pub fn drawer_create(&mut self, vert: &[u32], frag: &[u32], stride: u32, attributes: &[VkVertexInputAttributeDescription]) -> Result<DrawerId, String> {
        let d = self.device()?;
        self.drawers.push(Drawer { modules: [0, 0], pipeline: 0 });
        let id = self.drawers.len() - 1;
        self.drawers[id].modules[0] = shader_module(d.device, vert)?;
        self.drawers[id].modules[1] = shader_module(d.device, frag)?;
        let entry = b"main\0".as_ptr();
        let stages: [VkPipelineShaderStageCreateInfo; 2] = [
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_VERTEX_BIT, module: self.drawers[id].modules[0], p_name: entry, p_specialization_info: null() },
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_FRAGMENT_BIT, module: self.drawers[id].modules[1], p_name: entry, p_specialization_info: null() },
        ];
        let binding = VkVertexInputBindingDescription { binding: 0, stride: stride, input_rate: VERTEX_INPUT_RATE_INSTANCE };
        let vin = VkPipelineVertexInputStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            vertex_binding_description_count: 1,
            p_vertex_binding_descriptions: &binding,
            vertex_attribute_description_count: attributes.len() as u32,
            p_vertex_attribute_descriptions: attributes.as_ptr(),
        };
        let assembly = VkPipelineInputAssemblyStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, p_next: null(), flags: 0, topology: PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, primitive_restart_enable: FALSE };
        // viewport and scissor are dynamic (set in begin_frame); these values are placeholders
        let viewport = VkViewport { x: 0.0, y: 0.0, width: 1.0, height: 1.0, min_depth: 0.0, max_depth: 1.0 };
        let scissor = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: 1, height: 1 } };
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
            rasterization_samples: d.samples,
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
            layout: d.layout,
            render_pass: d.render_pass,
            subpass: 0,
            base_pipeline_handle: 0,
            base_pipeline_index: -1,
        };
        let mut pipeline: u64 = 0;
        // SAFETY: the info and all it points to (locals above, and `attributes`) live until the call returns
        let r = unsafe { vkCreateGraphicsPipelines(d.device, d.pipeline_cache, 1, &info, null(), &mut pipeline) };
        self.drawers[id].pipeline = pipeline;
        check("vkCreateGraphicsPipelines", r)?;
        Ok(id)
    }

    // The drawer's pipeline (0 for no such drawer).
    pub fn drawer_pipeline(&self, id: DrawerId) -> u64 {
        if id >= self.drawers.len() {
            return 0;
        }
        self.drawers[id].pipeline
    }

    // Destroys everything made here. The Gpu calls it when it is dropped, with the device idle.
    pub fn destroy(&mut self) {
        let d = match self.dev {
            Some(d) => d.device,
            None => return,
        };
        // SAFETY (the calls below): every handle is 0 (a no-op) or was made from this device, which is idle
        unsafe {
            for i in 0..self.drawers.len() {
                vkDestroyPipeline(d, self.drawers[i].pipeline, null());
                vkDestroyShaderModule(d, self.drawers[i].modules[0], null());
                vkDestroyShaderModule(d, self.drawers[i].modules[1], null());
            }
            vkDestroyDescriptorPool(d, self.pool, null());
            for i in 0..self.passes.len() {
                vkDestroyPipeline(d, self.passes[i].pipeline, null());
                vkDestroyPipelineLayout(d, self.passes[i].layout, null());
                vkDestroyDescriptorSetLayout(d, self.passes[i].set_layout, null());
                vkDestroyShaderModule(d, self.passes[i].module, null());
            }
            for i in 0..self.buffers.len() {
                vkDestroyBuffer(d, self.buffers[i].buffer, null());
                vkFreeMemory(d, self.buffers[i].memory, null());
            }
        }
        self.drawers.clear();
        self.passes.clear();
        self.binds.clear();
        self.buffers.clear();
        self.queue.clear();
        self.pool = 0;
        self.dev = None;
    }
}
