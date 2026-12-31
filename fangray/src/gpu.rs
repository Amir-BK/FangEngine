// fangray::gpu - a Vulkan 1.2 device that can trace rays, its memory, buffers, pictures and one queue. Apart from fangvk::gpu::Gpu, which asks for
// Vulkan 1.0 and must go on running where there are no ray cores. Every VkResult is checked and comes back as Err(String).
use crate::sys::*;
use fangvk::sys::*;
use std::ptr::null;

pub fn vk(what: &str, r: i32) -> Result<(), String> {
    if r == SUCCESS {
        Ok(())
    } else {
        Err(format!("{} failed with {}", what, r))
    }
}

#[derive(Clone, Copy)]
pub struct Buffer {
    pub handle: u64,
    pub memory: u64,
    pub size: u64,
    pub address: u64,
    pub mapped: *mut u8,
}

#[derive(Clone, Copy)]
pub struct Picture {
    pub handle: u64,
    pub view: u64,
    pub memory: u64, // 0: in a shared block
    pub width: u32,
    pub height: u32,
}

struct Block {
    memory: u64,
    kind: u32,
    used: u64,
}

const BLOCK: u64 = 256 << 20;
const STAGING: u64 = 64 << 20;

pub struct Gpu {
    pub instance: VkInstance,
    pub phys: VkPhysicalDevice,
    pub device: VkDevice,
    pub queue: VkQueue,
    pub family: u32,
    pub name: String,
    pub period: f32, // nanoseconds a tick of the time stamps
    pub surface: u64,
    pub pool: u64,
    pub cmd: VkCommandBuffer, // for uploads and builds; a frame has its own
    memory: VkPhysicalDeviceMemoryProperties,
    blocks: Vec<Block>,
    staging: Option<Buffer>,
    staged: u64,
    recording: bool,
    get_address: GetBufferAddress,
    pub create_as: CreateAs,
    pub destroy_as: DestroyAs,
    pub as_sizes: GetAsSizes,
    pub as_address: GetAsAddress,
    pub build_as: CmdBuildAs,
}

fn text(b: &[u8]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..n]).to_string()
}

fn proc_addr(instance: VkInstance, name: &[u8]) -> Result<usize, String> {
    // SAFETY: a live instance and a name that ends in 0
    let p = unsafe { vkGetInstanceProcAddr(instance, name.as_ptr()) };
    if p == 0 {
        return Err(format!("the Vulkan driver has no {}", text(name)));
    }
    Ok(p)
}

impl Gpu {
    // window: the module and the window handle (Windows), or none for pictures only.
    pub fn new(window: Option<(usize, usize)>) -> Result<Gpu, String> {
        let app = VkApplicationInfo { s_type: STRUCTURE_TYPE_APPLICATION_INFO, p_next: null(), p_application_name: b"fangray\0".as_ptr(), application_version: 1, p_engine_name: b"fang\0".as_ptr(), engine_version: 1, api_version: API_VERSION_1_2 };
        let exts: Vec<*const u8> = if window.is_some() { vec![b"VK_KHR_surface\0".as_ptr(), b"VK_KHR_win32_surface\0".as_ptr()] } else { Vec::new() };
        let info = VkInstanceCreateInfo { s_type: STRUCTURE_TYPE_INSTANCE_CREATE_INFO, p_next: null(), flags: 0, p_application_info: &app, enabled_layer_count: 0, pp_enabled_layer_names: null(), enabled_extension_count: exts.len() as u32, pp_enabled_extension_names: exts.as_ptr() };
        let mut instance: VkInstance = 0;
        // SAFETY: the structures above live for the call
        vk("vkCreateInstance", unsafe { vkCreateInstance(&info, null(), &mut instance) })?;
        let mut surface = 0u64;
        if let Some(w) = window {
            surface = make_surface(instance, w)?;
        }
        let mut n = 0u32;
        // SAFETY: the count first, then as many handles
        vk("vkEnumeratePhysicalDevices", unsafe { vkEnumeratePhysicalDevices(instance, &mut n, std::ptr::null_mut()) })?;
        let mut all = vec![0usize; n as usize];
        // SAFETY: room for n handles
        vk("vkEnumeratePhysicalDevices", unsafe { vkEnumeratePhysicalDevices(instance, &mut n, all.as_mut_ptr()) })?;
        // SAFETY: a function of Vulkan 1.1 with this signature
        let features2: GetFeatures2 = unsafe { std::mem::transmute::<usize, GetFeatures2>(proc_addr(instance, b"vkGetPhysicalDeviceFeatures2\0")?) };
        let mut best: Option<(VkPhysicalDevice, VkPhysicalDeviceProperties, u32)> = None;
        for &d in all.iter() {
            // SAFETY: plain data the driver fills
            let mut p: VkPhysicalDeviceProperties = unsafe { std::mem::zeroed() };
            // SAFETY: a live device
            unsafe { vkGetPhysicalDeviceProperties(d, &mut p) };
            let mut q = VkPhysicalDeviceRayQueryFeaturesKHR { s_type: STRUCTURE_TYPE_PHYSICAL_DEVICE_RAY_QUERY_FEATURES_KHR, p_next: std::ptr::null_mut(), ray_query: 0 };
            let mut f = VkPhysicalDeviceFeatures2 { s_type: STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, p_next: &mut q as *mut _ as *mut u8, features: [0; 55] };
            // SAFETY: a chain of two live structures
            unsafe { features2(d, &mut f) };
            if q.ray_query == 0 {
                continue;
            }
            let mut c = 0u32;
            // SAFETY: the count first, then as many records
            unsafe { vkGetPhysicalDeviceQueueFamilyProperties(d, &mut c, std::ptr::null_mut()) };
            let mut fam = vec![VkQueueFamilyProperties { queue_flags: 0, queue_count: 0, timestamp_valid_bits: 0, min_image_transfer_granularity: VkExtent3D { width: 0, height: 0, depth: 0 } }; c as usize];
            // SAFETY: room for c records
            unsafe { vkGetPhysicalDeviceQueueFamilyProperties(d, &mut c, fam.as_mut_ptr()) };
            let want = QUEUE_GRAPHICS_BIT | QUEUE_COMPUTE_BIT;
            let Some(at) = fam.iter().position(|x| x.queue_flags & want == want) else { continue };
            // a graphics card before one in the processor
            if best.is_none() || p.device_type == PHYSICAL_DEVICE_TYPE_DISCRETE_GPU {
                best = Some((d, p, at as u32));
            }
        }
        let Some((phys, props, family)) = best else { return Err("no graphics card here can trace rays (VK_KHR_ray_query)".to_string()) };
        // everything the card offers is switched on, but for what costs speed or is there for debuggers
        let mut rq = VkPhysicalDeviceRayQueryFeaturesKHR { s_type: STRUCTURE_TYPE_PHYSICAL_DEVICE_RAY_QUERY_FEATURES_KHR, p_next: std::ptr::null_mut(), ray_query: 0 };
        let mut acc = VkPhysicalDeviceAccelerationStructureFeaturesKHR { s_type: STRUCTURE_TYPE_PHYSICAL_DEVICE_ACCELERATION_STRUCTURE_FEATURES_KHR, p_next: &mut rq as *mut _ as *mut u8, features: [0; 5] };
        let acc = &mut acc as *mut VkPhysicalDeviceAccelerationStructureFeaturesKHR;
        let mut v12 = VkPhysicalDeviceVulkan12Features { s_type: STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, p_next: acc as *mut u8, features: [0; 47] };
        let v12 = &mut v12 as *mut VkPhysicalDeviceVulkan12Features;
        let mut f2 = VkPhysicalDeviceFeatures2 { s_type: STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, p_next: v12 as *mut u8, features: [0; 55] };
        // SAFETY: a chain of four live structures
        unsafe { features2(phys, &mut f2) };
        f2.features[0] = 0; // robustBufferAccess
        // SAFETY: the two live structures of the chain, written through the pointers the chain holds
        unsafe {
            (*v12).features[39] = 0; // bufferDeviceAddressCaptureReplay, ..MultiDevice
            (*v12).features[40] = 0;
            (*acc).features[1] = 0; // accelerationStructureCaptureReplay
        }
        let one = 1.0f32;
        let qi = VkDeviceQueueCreateInfo { s_type: STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, p_next: null(), flags: 0, queue_family_index: family, queue_count: 1, p_queue_priorities: &one };
        let mut names: Vec<*const u8> = vec![b"VK_KHR_acceleration_structure\0".as_ptr(), b"VK_KHR_ray_query\0".as_ptr(), b"VK_KHR_deferred_host_operations\0".as_ptr()];
        if window.is_some() {
            names.push(b"VK_KHR_swapchain\0".as_ptr());
        }
        let di = VkDeviceCreateInfo { s_type: STRUCTURE_TYPE_DEVICE_CREATE_INFO, p_next: &f2 as *const _ as *const u8, flags: 0, queue_create_info_count: 1, p_queue_create_infos: &qi, enabled_layer_count: 0, pp_enabled_layer_names: null(), enabled_extension_count: names.len() as u32, pp_enabled_extension_names: names.as_ptr(), p_enabled_features: null() };
        let mut device: VkDevice = 0;
        // SAFETY: the structures above live for the call
        vk("vkCreateDevice", unsafe { vkCreateDevice(phys, &di, null(), &mut device) })?;
        let mut queue: VkQueue = 0;
        // SAFETY: the queue asked for above
        unsafe { vkGetDeviceQueue(device, family, 0, &mut queue) };
        // SAFETY: plain data the driver fills
        let mut memory: VkPhysicalDeviceMemoryProperties = unsafe { std::mem::zeroed() };
        // SAFETY: a live device
        unsafe { vkGetPhysicalDeviceMemoryProperties(phys, &mut memory) };
        let pi = VkCommandPoolCreateInfo { s_type: STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, p_next: null(), flags: COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT, queue_family_index: family };
        let mut pool = 0u64;
        // SAFETY: a live device
        vk("vkCreateCommandPool", unsafe { vkCreateCommandPool(device, &pi, null(), &mut pool) })?;
        let mut limits = [0u8; std::mem::size_of::<VkPhysicalDeviceLimits>()];
        // SAFETY: the limits are plain data of that size
        unsafe { std::ptr::copy_nonoverlapping(&props.limits as *const _ as *const u8, limits.as_mut_ptr(), limits.len()) };
        let at = LIMITS_TIMESTAMP_PERIOD_AT;
        let period = f32::from_le_bytes([limits[at], limits[at + 1], limits[at + 2], limits[at + 3]]);
        // SAFETY (all six): the names belong to extensions switched on above, and the types are written from their declarations
        let mut g = unsafe {
            Gpu {
                instance, phys, device, queue, family, name: text(&props.device_name), period, surface, pool, cmd: 0, memory,
                blocks: Vec::new(), staging: None, staged: 0, recording: false,
                get_address: std::mem::transmute::<usize, GetBufferAddress>(proc_addr(instance, b"vkGetBufferDeviceAddress\0")?),
                create_as: std::mem::transmute::<usize, CreateAs>(proc_addr(instance, b"vkCreateAccelerationStructureKHR\0")?),
                destroy_as: std::mem::transmute::<usize, DestroyAs>(proc_addr(instance, b"vkDestroyAccelerationStructureKHR\0")?),
                as_sizes: std::mem::transmute::<usize, GetAsSizes>(proc_addr(instance, b"vkGetAccelerationStructureBuildSizesKHR\0")?),
                as_address: std::mem::transmute::<usize, GetAsAddress>(proc_addr(instance, b"vkGetAccelerationStructureDeviceAddressKHR\0")?),
                build_as: std::mem::transmute::<usize, CmdBuildAs>(proc_addr(instance, b"vkCmdBuildAccelerationStructuresKHR\0")?),
            }
        };
        g.cmd = g.command_buffer()?;
        Ok(g)
    }

    pub fn command_buffer(&self) -> Result<VkCommandBuffer, String> {
        let ci = VkCommandBufferAllocateInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, p_next: null(), command_pool: self.pool, level: COMMAND_BUFFER_LEVEL_PRIMARY, command_buffer_count: 1 };
        let mut c: VkCommandBuffer = 0;
        // SAFETY: a live pool
        vk("vkAllocateCommandBuffers", unsafe { vkAllocateCommandBuffers(self.device, &ci, &mut c) })?;
        Ok(c)
    }

    fn memory_type(&self, bits: u32, want: u32) -> Option<u32> {
        (0..self.memory.memory_type_count).find(|&i| bits & (1 << i) != 0 && self.memory.memory_types[i as usize].property_flags & want == want)
    }

    // near: in the card's own memory; otherwise the processor writes it, or (read) reads it.
    pub fn buffer(&mut self, size: u64, usage: u32, near: bool, read: bool) -> Result<Buffer, String> {
        let size = size.max(16);
        let ci = VkBufferCreateInfo { s_type: STRUCTURE_TYPE_BUFFER_CREATE_INFO, p_next: null(), flags: 0, size, usage, sharing_mode: SHARING_MODE_EXCLUSIVE, queue_family_index_count: 0, p_queue_family_indices: null() };
        let mut handle = 0u64;
        // SAFETY: a live device
        vk("vkCreateBuffer", unsafe { vkCreateBuffer(self.device, &ci, null(), &mut handle) })?;
        let mut req = VkMemoryRequirements { size: 0, alignment: 0, memory_type_bits: 0 };
        // SAFETY: the buffer just made
        unsafe { vkGetBufferMemoryRequirements(self.device, handle, &mut req) };
        let host = MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT;
        let kind = if near {
            self.memory_type(req.memory_type_bits, MEMORY_PROPERTY_DEVICE_LOCAL_BIT)
        } else if read {
            self.memory_type(req.memory_type_bits, host | MEMORY_PROPERTY_HOST_CACHED_BIT).or(self.memory_type(req.memory_type_bits, host))
        } else {
            self.memory_type(req.memory_type_bits, host)
        };
        let kind = kind.ok_or("no memory of the kind a buffer needs")?;
        let fl = VkMemoryAllocateFlagsInfo { s_type: STRUCTURE_TYPE_MEMORY_ALLOCATE_FLAGS_INFO, p_next: null(), flags: MEMORY_ALLOCATE_DEVICE_ADDRESS_BIT, device_mask: 0 };
        let addressed = usage & BUFFER_USAGE_SHADER_DEVICE_ADDRESS_BIT != 0;
        let ai = VkMemoryAllocateInfo { s_type: STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, p_next: if addressed { &fl as *const _ as *const u8 } else { null() }, allocation_size: req.size, memory_type_index: kind };
        let mut memory = 0u64;
        // SAFETY: the structures above live for the call
        vk(&format!("vkAllocateMemory ({} MB)", size >> 20), unsafe { vkAllocateMemory(self.device, &ai, null(), &mut memory) })?;
        // SAFETY: fresh memory of the size asked for
        vk("vkBindBufferMemory", unsafe { vkBindBufferMemory(self.device, handle, memory, 0) })?;
        let mut mapped: *mut u8 = std::ptr::null_mut();
        if !near {
            // SAFETY: host visible memory, mapped once for good
            vk("vkMapMemory", unsafe { vkMapMemory(self.device, memory, 0, WHOLE_SIZE, 0, &mut mapped) })?;
        }
        let mut address = 0;
        if addressed {
            let bi = VkBufferDeviceAddressInfo { s_type: STRUCTURE_TYPE_BUFFER_DEVICE_ADDRESS_INFO, p_next: null(), buffer: handle };
            // SAFETY: a buffer made with the address usage
            address = unsafe { (self.get_address)(self.device, &bi) };
        }
        Ok(Buffer { handle, memory, size, address, mapped })
    }

    pub fn free(&mut self, b: Buffer) {
        // SAFETY: the caller is done with it, and so is the card (the callers wait for it)
        unsafe {
            vkDestroyBuffer(self.device, b.handle, null());
            vkFreeMemory(self.device, b.memory, null());
        }
    }

    // own: with memory of its own, to be freed alone; otherwise out of shared blocks, for good.
    pub fn picture(&mut self, width: u32, height: u32, mips: u32, format: u32, usage: u32, own: bool) -> Result<Picture, String> {
        let ci = VkImageCreateInfo { s_type: STRUCTURE_TYPE_IMAGE_CREATE_INFO, p_next: null(), flags: 0, image_type: IMAGE_TYPE_2D, format, extent: VkExtent3D { width, height, depth: 1 }, mip_levels: mips, array_layers: 1, samples: SAMPLE_COUNT_1_BIT, tiling: IMAGE_TILING_OPTIMAL, usage, sharing_mode: SHARING_MODE_EXCLUSIVE, queue_family_index_count: 0, p_queue_family_indices: null(), initial_layout: IMAGE_LAYOUT_UNDEFINED };
        let mut handle = 0u64;
        // SAFETY: a live device
        vk("vkCreateImage", unsafe { vkCreateImage(self.device, &ci, null(), &mut handle) })?;
        let mut req = VkMemoryRequirements { size: 0, alignment: 0, memory_type_bits: 0 };
        // SAFETY: the image just made
        unsafe { vkGetImageMemoryRequirements(self.device, handle, &mut req) };
        let kind = self.memory_type(req.memory_type_bits, MEMORY_PROPERTY_DEVICE_LOCAL_BIT).ok_or("no memory of the kind a picture needs")?;
        let mut at = 0u64;
        let mut found = None;
        if !own {
            for (i, b) in self.blocks.iter().enumerate() {
                let start = b.used.div_ceil(req.alignment) * req.alignment;
                if b.kind == kind && start + req.size <= BLOCK {
                    found = Some(i);
                    at = start;
                    break;
                }
            }
        }
        let memory = match found {
            Some(i) => {
                self.blocks[i].used = at + req.size;
                self.blocks[i].memory
            }
            None => {
                let size = if own { req.size } else { BLOCK.max(req.size) };
                let ai = VkMemoryAllocateInfo { s_type: STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, p_next: null(), allocation_size: size, memory_type_index: kind };
                let mut m = 0u64;
                // SAFETY: a live device
                vk(&format!("vkAllocateMemory for pictures ({} MB)", size >> 20), unsafe { vkAllocateMemory(self.device, &ai, null(), &mut m) })?;
                if !own {
                    self.blocks.push(Block { memory: m, kind, used: req.size });
                }
                m
            }
        };
        // SAFETY: the range [at, at + size) of the memory is this picture's alone
        vk("vkBindImageMemory", unsafe { vkBindImageMemory(self.device, handle, memory, at) })?;
        let id = COMPONENT_SWIZZLE_IDENTITY;
        let vi = VkImageViewCreateInfo { s_type: STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, p_next: null(), flags: 0, image: handle, view_type: IMAGE_VIEW_TYPE_2D, format, components: VkComponentMapping { r: id, g: id, b: id, a: id }, subresource_range: whole(mips) };
        let mut view = 0u64;
        // SAFETY: a bound image
        vk("vkCreateImageView", unsafe { vkCreateImageView(self.device, &vi, null(), &mut view) })?;
        Ok(Picture { handle, view, memory: if own { memory } else { 0 }, width, height })
    }

    pub fn free_picture(&mut self, p: Picture) {
        // SAFETY: the callers wait for the card first
        unsafe {
            vkDestroyImageView(self.device, p.view, null());
            vkDestroyImage(self.device, p.handle, null());
            if p.memory != 0 {
                vkFreeMemory(self.device, p.memory, null());
            }
        }
    }

    // The command buffer for work outside a frame, begun if it is not; `finish` sends it off and waits.
    pub fn begin(&mut self) -> Result<VkCommandBuffer, String> {
        if !self.recording {
            let bi = VkCommandBufferBeginInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, p_next: null(), flags: COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, p_inheritance_info: null() };
            // SAFETY: not in use: `finish` waited for it
            vk("vkBeginCommandBuffer", unsafe { vkBeginCommandBuffer(self.cmd, &bi) })?;
            self.recording = true;
        }
        Ok(self.cmd)
    }

    pub fn finish(&mut self) -> Result<(), String> {
        if !self.recording {
            return Ok(());
        }
        self.recording = false;
        self.staged = 0;
        let si = VkSubmitInfo { s_type: STRUCTURE_TYPE_SUBMIT_INFO, p_next: null(), wait_semaphore_count: 0, p_wait_semaphores: null(), p_wait_dst_stage_mask: null(), command_buffer_count: 1, p_command_buffers: &self.cmd, signal_semaphore_count: 0, p_signal_semaphores: null() };
        // SAFETY: a recorded command buffer, waited for before anything it uses goes away
        unsafe {
            vk("vkEndCommandBuffer", vkEndCommandBuffer(self.cmd))?;
            vk("vkQueueSubmit", vkQueueSubmit(self.queue, 1, &si, 0))?;
            vk("vkDeviceWaitIdle", vkDeviceWaitIdle(self.device))
        }
    }

    // Puts bytes into the staging buffer and says where; sends off what is there when it is full.
    fn stage(&mut self, data: &[u8]) -> Result<(u64, u64), String> {
        if self.staging.is_none() {
            self.staging = Some(self.buffer(STAGING, BUFFER_USAGE_TRANSFER_SRC_BIT, false, false)?);
        }
        if self.staged + data.len() as u64 > STAGING {
            self.finish()?;
        }
        let s = self.staging.ok_or("no staging buffer")?;
        let at = self.staged;
        if at + data.len() as u64 > STAGING {
            return Err("a piece too large for the staging buffer".to_string());
        }
        // SAFETY: the range was checked against the buffer's size, and the card is not reading it
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), s.mapped.add(at as usize), data.len()) };
        self.staged = (at + data.len() as u64).div_ceil(16) * 16;
        Ok((s.handle, at))
    }

    pub fn fill(&mut self, b: &Buffer, at: u64, data: &[u8]) -> Result<(), String> {
        let mut done = 0usize;
        while done < data.len() {
            let n = (data.len() - done).min((STAGING / 2) as usize);
            let (h, from) = self.stage(&data[done..done + n])?;
            let c = self.begin()?;
            let r = VkBufferCopy { src_offset: from, dst_offset: at + done as u64, size: n as u64 };
            // SAFETY: both ranges lie inside their buffers
            unsafe { vkCmdCopyBuffer(c, h, b.handle, 1, &r) };
            done += n;
        }
        Ok(())
    }

    // Fills a block-compressed picture (16 bytes for 4 x 4 pixels) with all its mipmaps and makes it readable by shaders.
    pub fn fill_picture(&mut self, p: &Picture, mips: u32, data: &[u8]) -> Result<(), String> {
        let c = self.begin()?;
        self.layout(c, p.handle, mips, IMAGE_LAYOUT_UNDEFINED, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL);
        let mut at = 0usize;
        for m in 0..mips {
            let (w, h) = ((p.width >> m).max(1), (p.height >> m).max(1));
            let n = (w.div_ceil(4) * h.div_ceil(4) * 16) as usize;
            let piece = data.get(at..at + n).ok_or("a texture that is cut short")?;
            at += n;
            let (b, from) = self.stage(piece)?;
            let c = self.begin()?;
            let r = VkBufferImageCopy { buffer_offset: from, buffer_row_length: 0, buffer_image_height: 0, image_subresource: VkImageSubresourceLayers { aspect_mask: IMAGE_ASPECT_COLOR_BIT, mip_level: m, base_array_layer: 0, layer_count: 1 }, image_offset: VkOffset3D { x: 0, y: 0, z: 0 }, image_extent: VkExtent3D { width: w, height: h, depth: 1 } };
            // SAFETY: the piece is as long as this level needs
            unsafe { vkCmdCopyBufferToImage(c, b, p.handle, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &r) };
        }
        let c = self.begin()?;
        self.layout(c, p.handle, mips, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL);
        Ok(())
    }

    // Changes a picture's layout, with everything before finished and everything after waiting.
    pub fn layout(&self, c: VkCommandBuffer, image: u64, mips: u32, from: u32, to: u32) {
        let all = ACCESS_TRANSFER_READ_BIT | ACCESS_TRANSFER_WRITE_BIT | ACCESS_SHADER_READ_BIT | ACCESS_SHADER_WRITE_BIT;
        let stages = PIPELINE_STAGE_TRANSFER_BIT | PIPELINE_STAGE_COMPUTE_SHADER_BIT;
        let b = VkImageMemoryBarrier { s_type: STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, p_next: null(), src_access_mask: if from == IMAGE_LAYOUT_UNDEFINED { 0 } else { all }, dst_access_mask: if to == IMAGE_LAYOUT_PRESENT_SRC_KHR { 0 } else { all }, old_layout: from, new_layout: to, src_queue_family_index: QUEUE_FAMILY_IGNORED, dst_queue_family_index: QUEUE_FAMILY_IGNORED, image, subresource_range: whole(mips) };
        // SAFETY: a command buffer that is being recorded
        unsafe { vkCmdPipelineBarrier(c, stages, stages, 0, 0, null(), 0, null(), 1, &b) };
    }

    // Everything written so far is there for everything that follows.
    pub fn barrier(&self, c: VkCommandBuffer) {
        let built = ACCESS_ACCELERATION_STRUCTURE_READ_BIT_KHR | ACCESS_ACCELERATION_STRUCTURE_WRITE_BIT_KHR;
        let all = ACCESS_TRANSFER_READ_BIT | ACCESS_TRANSFER_WRITE_BIT | ACCESS_SHADER_READ_BIT | ACCESS_SHADER_WRITE_BIT | built;
        let stages = PIPELINE_STAGE_TRANSFER_BIT | PIPELINE_STAGE_COMPUTE_SHADER_BIT | PIPELINE_STAGE_ACCELERATION_STRUCTURE_BUILD_BIT_KHR;
        let b = VkMemoryBarrier { s_type: STRUCTURE_TYPE_MEMORY_BARRIER, p_next: null(), src_access_mask: all, dst_access_mask: all };
        // SAFETY: a command buffer that is being recorded
        unsafe { vkCmdPipelineBarrier(c, stages, stages, 0, 1, &b as *const _ as *const u8, 0, null(), 0, null()) };
    }

    pub fn wait(&self) {
        // SAFETY: a live device
        unsafe { vkDeviceWaitIdle(self.device) };
    }
}

pub fn whole(mips: u32) -> VkImageSubresourceRange {
    VkImageSubresourceRange { aspect_mask: IMAGE_ASPECT_COLOR_BIT, base_mip_level: 0, level_count: mips, base_array_layer: 0, layer_count: 1 }
}

#[cfg(windows)]
fn make_surface(instance: VkInstance, w: (usize, usize)) -> Result<u64, String> {
    use fangvk::win32::*;
    let ci = VkWin32SurfaceCreateInfoKHR { s_type: STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR, p_next: null(), flags: 0, hinstance: w.0, hwnd: w.1 };
    let mut s = 0u64;
    // SAFETY: the handles of a live window
    vk("vkCreateWin32SurfaceKHR", unsafe { vkCreateWin32SurfaceKHR(instance, &ci, null(), &mut s) })?;
    Ok(s)
}

#[cfg(not(windows))]
fn make_surface(_instance: VkInstance, _w: (usize, usize)) -> Result<u64, String> {
    Err("fangray opens a window on Windows only so far".to_string())
}
