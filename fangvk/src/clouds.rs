// fangvk::clouds - the cloud layer (FANG_VK_CLOUDS=1): volumetric cumulus ray-marched by shaders/cloud.frag over the finished scene.
// How it composites: with clouds on the render pass has two subpasses. Subpass 0 is the scene as ever; subpass 1 reads the scene's depth
// as an input attachment (every sample of it, so silhouettes stay antialiased), blends the clouds over the colour (premultiplied), then
// draws what goes on top (the see-through blend draw, the HUD) and resolves. With the switch off nothing here is used and the render
// pass, the pipelines and every frame are what they were.
// Large frames (more pixels than HALF_ABOVE) march the sky at half size (above THIRD_ABOVE at a third): a render pass of its own,
// recorded before the scene's (record_low), fills a target half as wide and high without reading any depth, and the cloud subpass takes
// its pixels from there wherever no surface lies within the ray's band of cloud (cloud.frag). The low pass is always begun and ended, so
// that the target's layout is right for the descriptor; on small frames the target is one pixel and nothing is drawn.
// This file holds the pass (Vulkan objects, parameter block) and the two noise textures the shader reads, made at start-up. Gpu (gpu.rs)
// makes the textures and the parameter buffer with its own helpers and hands the handles over. World anchoring and wind: the host gives
// the renderer's origin in the world and a game time (Gpu::cloud_anchor); here the origin is wrapped to PERIOD (which every noise
// period divides) and the time to TIME_PERIOD (after which the wind has gone a whole number of PERIODs), both in f64.
// The pass's inputs are a colour target to blend into and the scene's depth: to put it on another target, the render pass, the depth
// descriptor (frame_targets), the shader's scene_depth (DEPTH_SAMPLED) and the BLEND_ constants are what changes.
use crate::spv;
use crate::sys::*;

pub const PERIOD: f64 = 7680.0; // renderer units (23 km): the weather map repeats; the 3D noise periods (480 and 96) divide it
pub const PARAM_BYTES: usize = 224; // fourteen vec4, see cloud.frag
pub const SHADE_SIDE: i32 = 1024; // the map of what the clouds do to the light (cloud.frag with SHADOW): texels across one PERIOD
const SHADE_SUN: f32 = 0.999999; // that map is not made anew while the sun is within 0.08 degrees of where it was (the cosine)
const HALF_ABOVE: i64 = 1280 * 720; // pixels of the frame
const THIRD_ABOVE: i64 = 2560 * 1440; // and from here on at a third: the clouds are soft enough
pub const WEATHER_N: usize = 512; // texels of the weather map (15 units, 45 m each), stored with a border of one texel
pub const VOLUME_N: usize = 64; // voxels a side of the noise volume, stored as 8 x 8 slices with a border of one texel
pub const ATLAS_SIZE: usize = 8 * (VOLUME_N + 2);
const BASE: f32 = 230.0; // renderer units (3 m): the flat bases, 690 m
const TOP: f32 = 520.0; // the highest tops, 1560 m
const COVER: f32 = 0.27; // the fraction of the ground with cloud above it
const TIME_PERIOD: f64 = 19200.0; // seconds: cloud.frag's WIND (1.6, -0.4) moves (4, -1) PERIODs in it
pub const SUN_COLOUR: [f32; 3] = [1.0, 0.955, 0.87]; // the scenery has no sun colour of its own (its light is white, a little warm in the sky's glow)
// The share of the sky's colour that lights a cloud from around, at its base and at its top.
const AT_BASE: [f32; 3] = [0.71, 0.73, 0.76];
const AT_TOP: [f32; 3] = [0.87, 0.88, 0.90];
// How the pass is blended. The colour is premultiplied (ONE, ONE_MINUS_SRC_ALPHA). The alpha is "coverage over": on a target whose
// alpha is 1 (master's) it stays 1, and on one whose alpha says how much a pixel glows (1 none) a cloud takes the glow away.
// Nothing reads the destination's alpha.
const BLEND_ALPHA_SRC: u32 = BLEND_FACTOR_ONE;
const BLEND_ALPHA_DST: u32 = BLEND_FACTOR_ONE_MINUS_SRC_ALPHA;
const HAZE_START: f32 = 1500.0; // units: the haze of the clouds where the scenery's fog is nearer than this (no far pass)
const HAZE_END: f32 = 10000.0;
const SHADOW: f32 = 0.42; // how much a thick cloud's shadow takes off the ground

pub struct CloudPass {
    pub on: bool,   // FANG_VK_CLOUDS=1 (and a plain D32 depth buffer)
    pub done: bool, // this frame is in subpass 1 and the clouds are drawn
    pub ubo: [u64; 2],
    pub ubo_mem: [u64; 2],
    pub ubo_ptr: [*mut u8; 2],
    set_layout: u64,
    layout: u64,
    pool: u64,
    set: [u64; 2],
    set_count: usize,
    sampler: u64,
    module: u64,
    pipe: u64,
    cover: f32,
    usual: f32, // the cover without weather
    params: [f32; 56],
    // the half-size march: its render pass and pipeline, and the target (made and freed by Gpu with the frame's images)
    half: bool,
    low_ready: bool,
    low_pass: u64,
    low_module: u64,
    low_pipe: u64,
    pub low_image: u64,
    pub low_mem: u64,
    pub low_view: u64,
    low_fb: u64,
    low_extent: VkExtent2D,
    // with the richer look: its set as set 1, the pipelines that read it (without and with a time of day), and the map of the shade
    pub mode: usize, // of the frame being recorded: 0 without the look, LOOK or TIMED with it
    pub windowed: bool, // true in windowed play (set by Gpu::new_windowed_with); offscreen stays false for bit-exact frames
    look_set: [u64; 2],
    look_layout: u64,
    look_modules: [u64; 4],
    look_pipes: [u64; 4], // of LOOK and TIMED each: the clouds, the half-size march
    shade_module: u64,
    shade_pass: u64,
    shade_pipe: u64,
    pub shade_image: u64,
    pub shade_mem: u64,
    pub shade_view: u64,
    shade_fb: u64,
    shade_ready: bool,
    shade_tape_play: bool,
    shade_mode: usize,
    shade_origin: [f32; 2],
    shade_time: f32,
    shade_sun: [f32; 3],
    shade_cover: f32,
}

pub const LOOK: usize = 1;
pub const TIMED: usize = 2;

fn vk(what: &str, r: i32) -> Result<(), String> {
    if r == SUCCESS {
        Ok(())
    } else {
        Err(format!("{} failed ({})", what, r))
    }
}

fn shader_module(device: VkDevice, words: &[u32]) -> Result<u64, String> {
    let info = VkShaderModuleCreateInfo { s_type: STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, p_next: std::ptr::null(), flags: 0, code_size: words.len() * 4, p_code: words.as_ptr() };
    let mut module: u64 = 0;
    // SAFETY: `words` is a whole SPIR-V module and outlives the call
    let r = unsafe { vkCreateShaderModule(device, &info, std::ptr::null(), &mut module) };
    vk("vkCreateShaderModule", r)?;
    Ok(module)
}

// Is the switch set? `depth_format` must be the plain 32-bit one, whose view the shader can read.
pub fn wanted(depth_format: u32) -> bool {
    wanted_with(depth_format, None)
}

pub fn wanted_with(depth_format: u32, forced: Option<bool>) -> bool {
    let on = match forced {
        Some(v) => v,
        None => match std::env::var("FANG_VK_CLOUDS") {
            Ok(v) => v == "1",
            Err(_) => false,
        },
    };
    if on && depth_format != FORMAT_D32_SFLOAT {
        eprintln!("fangvk: no clouds: the depth buffer is not D32_SFLOAT");
        return false;
    }
    on
}

impl CloudPass {
    pub fn off() -> CloudPass {
        CloudPass { on: false, done: false, ubo: [0; 2], ubo_mem: [0; 2], ubo_ptr: [std::ptr::null_mut(); 2], set_layout: 0, layout: 0, pool: 0, set: [0; 2], set_count: 0, sampler: 0, module: 0, pipe: 0, cover: COVER, usual: COVER, params: [0.0; 56],
            half: false, low_ready: false, low_pass: 0, low_module: 0, low_pipe: 0, low_image: 0, low_mem: 0, low_view: 0, low_fb: 0, low_extent: VkExtent2D { width: 1, height: 1 },
            mode: 0, windowed: false, look_set: [0; 2], look_layout: 0, look_modules: [0; 4], look_pipes: [0; 4], shade_module: 0, shade_pass: 0, shade_pipe: 0, shade_image: 0, shade_mem: 0, shade_view: 0, shade_fb: 0,
            shade_ready: false, shade_tape_play: false, shade_mode: 0, shade_origin: [0.0; 2], shade_time: 0.0, shade_sun: [0.0; 3], shade_cover: 0.0 }
    }

    // The subpass that the see-through draw and the overlay belong to.
    pub fn overlay_subpass(&self) -> u32 {
        if self.on {
            1
        } else {
            0
        }
    }

    // The size of the half-size target for a frame of width x height (and whether the march is at half size at all).
    pub fn low_size(&mut self, width: i32, height: i32) -> (i32, i32) {
        self.half = (width as i64) * (height as i64) > HALF_ABOVE;
        let k = if (width as i64) * (height as i64) > THIRD_ABOVE { 3 } else { 2 };
        let (w, h) = if self.half { ((width + k - 1) / k, (height + k - 1) / k) } else { (1, 1) };
        self.low_extent = VkExtent2D { width: w as u32, height: h as u32 };
        let p = &mut self.params;
        p[52] = width as f32;
        p[53] = height as f32;
        p[54] = w as f32;
        p[55] = h as f32;
        (w, h)
    }

    // The render pass of the half-size march: one colour target, left ready to be sampled.
    pub fn create_low_pass(&mut self, device: VkDevice, hdr: bool) -> Result<(), String> {
        let fmt = if hdr { FORMAT_R16G16B16A16_SFLOAT } else { FORMAT_R8G8B8A8_UNORM };
        self.low_pass = self.create_single_pass(device, fmt)?;
        Ok(())
    }

    fn create_single_pass(&self, device: VkDevice, format: u32) -> Result<u64, String> {
        let color = VkAttachmentDescription {
            flags: 0,
            format: format,
            samples: 1,
            load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            store_op: ATTACHMENT_STORE_OP_STORE,
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
            final_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
        };
        let color_ref = VkAttachmentReference { attachment: 0, layout: IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL };
        let subpass = VkSubpassDescription {
            flags: 0,
            pipeline_bind_point: PIPELINE_BIND_POINT_GRAPHICS,
            input_attachment_count: 0,
            p_input_attachments: std::ptr::null(),
            color_attachment_count: 1,
            p_color_attachments: &color_ref,
            p_resolve_attachments: std::ptr::null(),
            p_depth_stencil_attachment: std::ptr::null(),
            preserve_attachment_count: 0,
            p_preserve_attachments: std::ptr::null(),
        };
        let deps: [VkSubpassDependency; 2] = [
            VkSubpassDependency {
                src_subpass: SUBPASS_EXTERNAL,
                dst_subpass: 0,
                src_stage_mask: PIPELINE_STAGE_VERTEX_SHADER_BIT | PIPELINE_STAGE_FRAGMENT_SHADER_BIT, // (the puffs' corners read the shade)
                dst_stage_mask: PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
                src_access_mask: 0,
                dst_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
                dependency_flags: 0,
            },
            VkSubpassDependency {
                src_subpass: 0,
                dst_subpass: SUBPASS_EXTERNAL,
                src_stage_mask: PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
                dst_stage_mask: PIPELINE_STAGE_VERTEX_SHADER_BIT | PIPELINE_STAGE_FRAGMENT_SHADER_BIT,
                src_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
                dst_access_mask: ACCESS_SHADER_READ_BIT,
                dependency_flags: 0,
            },
        ];
        let info = VkRenderPassCreateInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: 0,
            attachment_count: 1,
            p_attachments: &color,
            subpass_count: 1,
            p_subpasses: &subpass,
            dependency_count: 2,
            p_dependencies: deps.as_ptr(),
        };
        let mut rp: u64 = 0;
        // SAFETY: valid device; the info and everything it points to live until the call returns
        let r = unsafe { vkCreateRenderPass(device, &info, std::ptr::null(), &mut rp) };
        vk("vkCreateRenderPass", r)?;
        Ok(rp)
    }

    // The render pass with the cloud subpass: the attachments of the plain one (multisampled colour, depth, resolve; or colour and
    // depth), so the framebuffer is made the same way. `kept`: for the richer look, whose passes over the picture read the colour and the
    // depth (post.rs) in linear HDR (RGBA16F).
    pub fn render_pass(&self, device: VkDevice, depth_format: u32, samples: u32, kept: bool) -> Result<u64, String> {
        let msaa = samples > 1;
        let color_fmt = if kept { FORMAT_R16G16B16A16_SFLOAT } else { FORMAT_R8G8B8A8_UNORM };
        let color = VkAttachmentDescription {
            flags: 0,
            format: color_fmt,
            samples: samples,
            load_op: ATTACHMENT_LOAD_OP_CLEAR,
            store_op: if msaa { ATTACHMENT_STORE_OP_DONT_CARE } else { ATTACHMENT_STORE_OP_STORE },
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
            final_layout: if msaa || kept { IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL } else { IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL },
        };
        let depth = VkAttachmentDescription {
            flags: 0,
            format: depth_format,
            samples: samples,
            load_op: ATTACHMENT_LOAD_OP_CLEAR,
            store_op: if kept { ATTACHMENT_STORE_OP_STORE } else { ATTACHMENT_STORE_OP_DONT_CARE },
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
            final_layout: IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL,
        };
        let resolve = VkAttachmentDescription {
            flags: 0,
            format: color_fmt,
            samples: 1,
            load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            store_op: ATTACHMENT_STORE_OP_STORE,
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
            final_layout: if kept { IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL } else { IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL },
        };
        let attachments: [VkAttachmentDescription; 3] = [color, depth, resolve];
        let color_ref = VkAttachmentReference { attachment: 0, layout: IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL };
        let depth_ref = VkAttachmentReference { attachment: 1, layout: IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
        let read_ref = VkAttachmentReference { attachment: 1, layout: IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL };
        let resolve_ref = VkAttachmentReference { attachment: 2, layout: IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL };
        let subpasses: [VkSubpassDescription; 2] = [
            VkSubpassDescription {
                flags: 0,
                pipeline_bind_point: PIPELINE_BIND_POINT_GRAPHICS,
                input_attachment_count: 0,
                p_input_attachments: std::ptr::null(),
                color_attachment_count: 1,
                p_color_attachments: &color_ref,
                p_resolve_attachments: std::ptr::null(),
                p_depth_stencil_attachment: &depth_ref,
                preserve_attachment_count: 0,
                p_preserve_attachments: std::ptr::null(),
            },
            // the depth is read by the cloud shader and tested (never written) by the see-through draw
            VkSubpassDescription {
                flags: 0,
                pipeline_bind_point: PIPELINE_BIND_POINT_GRAPHICS,
                input_attachment_count: 1,
                p_input_attachments: &read_ref,
                color_attachment_count: 1,
                p_color_attachments: &color_ref,
                p_resolve_attachments: if msaa { &resolve_ref } else { std::ptr::null() },
                p_depth_stencil_attachment: &read_ref,
                preserve_attachment_count: 0,
                p_preserve_attachments: std::ptr::null(),
            },
        ];
        let attach_stages = PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT | PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT | PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT;
        let deps: [VkSubpassDependency; 4] = [
            VkSubpassDependency {
                src_subpass: SUBPASS_EXTERNAL,
                dst_subpass: 0,
                src_stage_mask: PIPELINE_STAGE_TRANSFER_BIT,
                dst_stage_mask: attach_stages,
                src_access_mask: ACCESS_TRANSFER_READ_BIT,
                dst_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT | ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT,
                dependency_flags: 0,
            },
            VkSubpassDependency {
                src_subpass: SUBPASS_EXTERNAL,
                dst_subpass: 1,
                src_stage_mask: PIPELINE_STAGE_TRANSFER_BIT,
                dst_stage_mask: PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
                src_access_mask: ACCESS_TRANSFER_READ_BIT,
                dst_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
                dependency_flags: 0,
            },
            VkSubpassDependency {
                src_subpass: 0,
                dst_subpass: 1,
                src_stage_mask: attach_stages,
                dst_stage_mask: PIPELINE_STAGE_FRAGMENT_SHADER_BIT | attach_stages,
                src_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT | ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT,
                dst_access_mask: ACCESS_INPUT_ATTACHMENT_READ_BIT | ACCESS_DEPTH_STENCIL_ATTACHMENT_READ_BIT | ACCESS_COLOR_ATTACHMENT_READ_BIT | ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
                dependency_flags: DEPENDENCY_BY_REGION_BIT,
            },
            VkSubpassDependency {
                src_subpass: 1,
                dst_subpass: SUBPASS_EXTERNAL,
                src_stage_mask: PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
                dst_stage_mask: PIPELINE_STAGE_TRANSFER_BIT,
                src_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
                dst_access_mask: ACCESS_TRANSFER_READ_BIT,
                dependency_flags: 0,
            },
        ];
        let count: u32 = if msaa { 3 } else { 2 };
        let info = VkRenderPassCreateInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: 0,
            attachment_count: count,
            p_attachments: attachments.as_ptr(),
            subpass_count: 2,
            p_subpasses: subpasses.as_ptr(),
            dependency_count: 4,
            p_dependencies: deps.as_ptr(),
        };
        let mut rp: u64 = 0;
        // SAFETY: valid device; the info and everything it points to live until the call returns
        let r = unsafe { vkCreateRenderPass(device, &info, std::ptr::null(), &mut rp) };
        vk("vkCreateRenderPass", r)?;
        Ok(rp)
    }

    // The descriptor sets and the pipeline. `vert` is sky.vert's module (the screen-covering triangle), `sampler` the renderer's linear,
    // clamping one, the views those of the weather map and the noise atlas; `ubo[0..frames]` have been set (PARAM_BYTES bytes each).
    pub fn create(&mut self, device: VkDevice, cache: u64, render_pass: u64, samples: u32, vert: u64, sampler: u64, weather: u64, atlas: u64, frames: usize) -> Result<(), String> {
        self.cover = COVER;
        self.usual = self.cover;
        if samples > 1 {
            self.module = shader_module(device, &spv::CLOUD_FRAG)?;
        } else {
            self.module = shader_module(device, &spv::CLOUD1_FRAG)?;
        }
        self.low_module = shader_module(device, &spv::CLOUD_LOW_FRAG)?;

        let bindings: [VkDescriptorSetLayoutBinding; 5] = [
            VkDescriptorSetLayoutBinding { binding: 0, descriptor_type: DESCRIPTOR_TYPE_INPUT_ATTACHMENT, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: std::ptr::null() },
            VkDescriptorSetLayoutBinding { binding: 1, descriptor_type: DESCRIPTOR_TYPE_UNIFORM_BUFFER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: std::ptr::null() },
            VkDescriptorSetLayoutBinding { binding: 2, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: std::ptr::null() },
            VkDescriptorSetLayoutBinding { binding: 3, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: std::ptr::null() },
            VkDescriptorSetLayoutBinding { binding: 4, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: std::ptr::null() },
        ];
        let sl_info = VkDescriptorSetLayoutCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, p_next: std::ptr::null(), flags: 0, binding_count: 5, p_bindings: bindings.as_ptr() };
        let mut set_layout: u64 = 0;
        // SAFETY: valid device; `bindings` outlives the call
        let r = unsafe { vkCreateDescriptorSetLayout(device, &sl_info, std::ptr::null(), &mut set_layout) };
        vk("vkCreateDescriptorSetLayout", r)?;
        self.set_layout = set_layout;

        // the scenery layout's push constant range, as the far layout has, so that its constants stay valid across the pipelines
        let range = VkPushConstantRange { stage_flags: SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, offset: 0, size: 128 };
        let sets: [u64; 1] = [set_layout];
        let linfo = VkPipelineLayoutCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: 0,
            set_layout_count: 1,
            p_set_layouts: sets.as_ptr(),
            push_constant_range_count: 1,
            p_push_constant_ranges: &range,
        };
        let mut layout: u64 = 0;
        // SAFETY: valid device; `linfo`, `sets` and `range` outlive the call
        let r = unsafe { vkCreatePipelineLayout(device, &linfo, std::ptr::null(), &mut layout) };
        vk("vkCreatePipelineLayout", r)?;
        self.layout = layout;

        let fc = frames.max(1).min(2) as u32;
        let sizes: [VkDescriptorPoolSize; 3] = [
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_INPUT_ATTACHMENT, descriptor_count: fc },
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_UNIFORM_BUFFER, descriptor_count: fc },
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: fc * 3 },
        ];
        let pinfo = VkDescriptorPoolCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, p_next: std::ptr::null(), flags: 0, max_sets: fc, pool_size_count: 3, p_pool_sizes: sizes.as_ptr() };
        let mut pool: u64 = 0;
        // SAFETY: valid device; `pinfo` and `sizes` outlive the call
        let r = unsafe { vkCreateDescriptorPool(device, &pinfo, std::ptr::null(), &mut pool) };
        vk("vkCreateDescriptorPool", r)?;
        self.pool = pool;
        let layouts: [u64; 2] = [set_layout, set_layout];
        let ainfo = VkDescriptorSetAllocateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, p_next: std::ptr::null(), descriptor_pool: pool, descriptor_set_count: fc, p_set_layouts: layouts.as_ptr() };
        let mut alloc_sets: [u64; 2] = [0; 2];
        // SAFETY: valid device; the pool has room for `fc` sets, `layouts` outlives the call
        let r = unsafe { vkAllocateDescriptorSets(device, &ainfo, alloc_sets.as_mut_ptr()) };
        vk("vkAllocateDescriptorSets", r)?;
        self.set = alloc_sets;
        self.set_count = fc as usize;

        self.sampler = sampler;
        let infos: [VkDescriptorImageInfo; 2] = [
            VkDescriptorImageInfo { sampler: sampler, image_view: weather, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL },
            VkDescriptorImageInfo { sampler: sampler, image_view: atlas, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL },
        ];
        for s in 0..self.set_count {
            let binfo = VkDescriptorBufferInfo { buffer: self.ubo[s], offset: 0, range: PARAM_BYTES as u64 };
            let writes: [VkWriteDescriptorSet; 3] = [
                VkWriteDescriptorSet {
                    s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                    p_next: std::ptr::null(),
                    dst_set: self.set[s],
                    dst_binding: 1,
                    dst_array_element: 0,
                    descriptor_count: 1,
                    descriptor_type: DESCRIPTOR_TYPE_UNIFORM_BUFFER,
                    p_image_info: std::ptr::null(),
                    p_buffer_info: &binfo,
                    p_texel_buffer_view: std::ptr::null(),
                },
                VkWriteDescriptorSet {
                    s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                    p_next: std::ptr::null(),
                    dst_set: self.set[s],
                    dst_binding: 2,
                    dst_array_element: 0,
                    descriptor_count: 1,
                    descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
                    p_image_info: &infos[0],
                    p_buffer_info: std::ptr::null(),
                    p_texel_buffer_view: std::ptr::null(),
                },
                VkWriteDescriptorSet {
                    s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                    p_next: std::ptr::null(),
                    dst_set: self.set[s],
                    dst_binding: 3,
                    dst_array_element: 0,
                    descriptor_count: 1,
                    descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
                    p_image_info: &infos[1],
                    p_buffer_info: std::ptr::null(),
                    p_texel_buffer_view: std::ptr::null(),
                },
            ];
            // SAFETY: valid device; the set is not in use (nothing was recorded yet); `writes`, `binfo` and `infos` outlive the call
            unsafe { vkUpdateDescriptorSets(device, 3, writes.as_ptr(), 0, std::ptr::null()) };
        }

        self.pipe = self.create_pipeline(device, cache, self.layout, render_pass, 1, samples, vert, self.module, TRUE, false)?;
        self.low_pipe = self.create_pipeline(device, cache, self.layout, self.low_pass, 0, 1, vert, self.low_module, FALSE, false)?;
        Ok(())
    }

    // With the richer look: the layout with the look's set as set 1, the framebuffer and the pipeline of the shade's map (its image has
    // been made: shade_view), and the pipelines for the light without a time of day.
    pub fn create_look(&mut self, device: VkDevice, cache: u64, vert: u64, look_layout: u64, look_sets: [u64; 2]) -> Result<(), String> {
        self.look_set = look_sets;
        let range = VkPushConstantRange { stage_flags: SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, offset: 0, size: 128 };
        let sets: [u64; 2] = [self.set_layout, look_layout];
        let linfo = VkPipelineLayoutCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: 0,
            set_layout_count: 2,
            p_set_layouts: sets.as_ptr(),
            push_constant_range_count: 1,
            p_push_constant_ranges: &range,
        };
        let mut layout: u64 = 0;
        // SAFETY: valid device; `linfo`, `sets` and `range` outlive the call
        let r = unsafe { vkCreatePipelineLayout(device, &linfo, std::ptr::null(), &mut layout) };
        vk("vkCreatePipelineLayout", r)?;
        self.look_layout = layout;
        self.shade_pass = self.create_single_pass(device, FORMAT_R8G8B8A8_UNORM)?;
        let views: [u64; 1] = [self.shade_view];
        let info = VkFramebufferCreateInfo {
            s_type: STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: 0,
            render_pass: self.shade_pass,
            attachment_count: 1,
            p_attachments: views.as_ptr(),
            width: SHADE_SIDE as u32,
            height: SHADE_SIDE as u32,
            layers: 1,
        };
        let mut fb: u64 = 0;
        // SAFETY: the view belongs to this device and matches the render pass
        let r = unsafe { vkCreateFramebuffer(device, &info, std::ptr::null(), &mut fb) };
        vk("vkCreateFramebuffer", r)?;
        self.shade_fb = fb;
        self.shade_ready = false;
        self.shade_tape_play = std::env::var("FANG_TAPE_PLAY").is_ok();
        self.shade_module = shader_module(device, &spv::CLOUD_SHADOW_FRAG)?;
        self.shade_pipe = self.create_pipeline(device, cache, self.layout, self.shade_pass, 0, 1, vert, self.shade_module, FALSE, false)?;
        Ok(())
    }

    // The clouds and their half-size march in the look's light: `mode` LOOK, or TIMED for the light of a time of day. Either is made for its first frame.
    pub fn create_look_pipes(&mut self, device: VkDevice, cache: u64, render_pass: u64, samples: u32, vert: u64, mode: usize) -> Result<(), String> {
        let k = (mode - LOOK) * 2;
        self.look_modules[k] = if mode == TIMED {
            if samples > 1 { shader_module(device, &spv::TIME_CLOUD_FRAG)? } else { shader_module(device, &spv::TIME_CLOUD1_FRAG)? }
        } else {
            if samples > 1 { shader_module(device, &spv::LOOK_CLOUD_FRAG)? } else { shader_module(device, &spv::LOOK_CLOUD1_FRAG)? }
        };
        self.look_modules[k + 1] = if mode == TIMED { shader_module(device, &spv::TIME_CLOUD_LOW_FRAG)? } else { shader_module(device, &spv::LOOK_CLOUD_LOW_FRAG)? };
        self.look_pipes[k] = self.create_pipeline(device, cache, self.look_layout, render_pass, 1, samples, vert, self.look_modules[k], TRUE, true)?;
        self.look_pipes[k + 1] = self.create_pipeline(device, cache, self.look_layout, self.low_pass, 0, 1, vert, self.look_modules[k + 1], FALSE, false)?;
        Ok(())
    }

    // Binds this frame's pipeline (`k` 0: the clouds, 1: the half-size march) and its sets.
    fn bind(&self, cmd: VkCommandBuffer, slot: usize, k: usize) {
        let s = if slot < self.set_count { slot } else { 0 };
        let sets: [u64; 2] = [self.set[s], self.look_set[s]];
        let mut pipe = if k == 0 { self.pipe } else { self.low_pipe };
        let mut layout = self.layout;
        let mut count = 1;
        if self.mode != 0 {
            pipe = self.look_pipes[(self.mode - LOOK) * 2 + k];
            layout = self.look_layout;
            count = 2;
        }
        // SAFETY: recording inside the render pass the pipeline was made for; its layout was made from the layouts of these sets
        unsafe {
            vkCmdBindPipeline(cmd, PIPELINE_BIND_POINT_GRAPHICS, pipe);
            vkCmdBindDescriptorSets(cmd, PIPELINE_BIND_POINT_GRAPHICS, layout, 0, count, sets.as_ptr(), 0, std::ptr::null());
        }
    }

    // The map of what the clouds do to the light, for the look's shaders: after the parameters are in place (record_low), before the scene.
    // In windowed play (without FANG_TAPE_PLAY), skips re-rendering when the shaded state has barely moved.
    fn record_shade(&mut self, cmd: VkCommandBuffer, slot: usize) {
        let origin = [self.params[16], self.params[17]];
        let cover = self.params[18];
        let sun = [self.params[20], self.params[21], self.params[22]];
        let time = self.params[35];
        if self.windowed
            && !self.shade_tape_play
            && self.shade_ready
            && self.shade_mode == self.mode
            && wrapped_delta(time, self.shade_time, TIME_PERIOD) < 0.25
            && wrapped_delta(origin[0], self.shade_origin[0], PERIOD) < 0.5
            && wrapped_delta(origin[1], self.shade_origin[1], PERIOD) < 0.5
            && sun[0] * self.shade_sun[0] + sun[1] * self.shade_sun[1] + sun[2] * self.shade_sun[2] > SHADE_SUN
            && cover == self.shade_cover
        {
            return;
        }
        let area = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: SHADE_SIDE as u32, height: SHADE_SIDE as u32 } };
        let begin = VkRenderPassBeginInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
            p_next: std::ptr::null(),
            render_pass: self.shade_pass,
            framebuffer: self.shade_fb,
            render_area: area,
            clear_value_count: 0,
            p_clear_values: std::ptr::null(),
        };
        let viewport = VkViewport { x: 0.0, y: 0.0, width: SHADE_SIDE as f32, height: SHADE_SIDE as f32, min_depth: 0.0, max_depth: 1.0 };
        let s = if slot < self.set_count { slot } else { 0 };
        let sets: [u64; 1] = [self.set[s]];
        // SAFETY: recording outside a render pass; the pipeline belongs to the low pass and its layout to the set
        unsafe {
            vkCmdBeginRenderPass(cmd, &begin, SUBPASS_CONTENTS_INLINE);
            vkCmdSetViewport(cmd, 0, 1, &viewport);
            vkCmdSetScissor(cmd, 0, 1, &area);
            vkCmdBindPipeline(cmd, PIPELINE_BIND_POINT_GRAPHICS, self.shade_pipe);
            vkCmdBindDescriptorSets(cmd, PIPELINE_BIND_POINT_GRAPHICS, self.layout, 0, 1, sets.as_ptr(), 0, std::ptr::null());
            vkCmdDraw(cmd, 3, 1, 0, 0);
            vkCmdEndRenderPass(cmd);
        }
        self.shade_ready = true;
        self.shade_mode = self.mode;
        self.shade_origin = origin;
        self.shade_time = time;
        self.shade_sun = sun;
        self.shade_cover = cover;
    }

    // For the look's block: from places counted from `origin` (Gpu::look_origin) to the clouds' own, the height of their base, and 1.
    pub fn for_look(&self, origin: [f32; 2]) -> [f32; 4] {
        [self.params[16] - origin[0], self.params[17] - origin[1], BASE, 1.0]
    }

    // A pipeline of the screen-covering triangle without depth: subpass 1's (premultiplied alpha over the colour, BLEND_ALPHA_*) or
    // the half-size march's (no blending). With `look_alpha`, attenuates destination ambient_share by cloud transmittance (1 - src.a).
    fn create_pipeline(&self, device: VkDevice, cache: u64, layout: u64, render_pass: u64, subpass: u32, samples: u32, vert: u64, frag: u64, blending: u32, look_alpha: bool) -> Result<u64, String> {
        let entry = b"main\0".as_ptr();
        let stages: [VkPipelineShaderStageCreateInfo; 2] = [
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: std::ptr::null(), flags: 0, stage: SHADER_STAGE_VERTEX_BIT, module: vert, p_name: entry, p_specialization_info: std::ptr::null() },
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: std::ptr::null(), flags: 0, stage: SHADER_STAGE_FRAGMENT_BIT, module: frag, p_name: entry, p_specialization_info: std::ptr::null() },
        ];
        let vin = VkPipelineVertexInputStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: 0,
            vertex_binding_description_count: 0,
            p_vertex_binding_descriptions: std::ptr::null(),
            vertex_attribute_description_count: 0,
            p_vertex_attribute_descriptions: std::ptr::null(),
        };
        let assembly = VkPipelineInputAssemblyStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, p_next: std::ptr::null(), flags: 0, topology: PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, primitive_restart_enable: FALSE };
        // viewport and scissor are dynamic (set in begin_frame, and they hold across the subpasses); these are placeholders
        let viewport = VkViewport { x: 0.0, y: 0.0, width: 1.0, height: 1.0, min_depth: 0.0, max_depth: 1.0 };
        let scissor = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: 1, height: 1 } };
        let dynamic_states: [u32; 2] = [DYNAMIC_STATE_VIEWPORT, DYNAMIC_STATE_SCISSOR];
        let dstate = VkPipelineDynamicStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, p_next: std::ptr::null(), flags: 0, dynamic_state_count: 2, p_dynamic_states: dynamic_states.as_ptr() };
        let vstate = VkPipelineViewportStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, p_next: std::ptr::null(), flags: 0, viewport_count: 1, p_viewports: &viewport, scissor_count: 1, p_scissors: &scissor };
        let raster = VkPipelineRasterizationStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
            p_next: std::ptr::null(),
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
        // one shader invocation a pixel (the shader reads every depth sample itself)
        let multisample = VkPipelineMultisampleStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: 0,
            rasterization_samples: samples,
            sample_shading_enable: FALSE,
            min_sample_shading: 0.0,
            p_sample_mask: std::ptr::null(),
            alpha_to_coverage_enable: FALSE,
            alpha_to_one_enable: FALSE,
        };
        let keep = VkStencilOpState { fail_op: STENCIL_OP_KEEP, pass_op: STENCIL_OP_KEEP, depth_fail_op: STENCIL_OP_KEEP, compare_op: COMPARE_OP_ALWAYS, compare_mask: 0, write_mask: 0, reference: 0 };
        let depth = VkPipelineDepthStencilStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: 0,
            depth_test_enable: FALSE,
            depth_write_enable: FALSE,
            depth_compare_op: COMPARE_OP_ALWAYS,
            depth_bounds_test_enable: FALSE,
            stencil_test_enable: FALSE,
            front: keep,
            back: keep,
            min_depth_bounds: 0.0,
            max_depth_bounds: 1.0,
        };
        let blend_att = VkPipelineColorBlendAttachmentState {
            blend_enable: blending,
            src_color_blend_factor: BLEND_FACTOR_ONE,
            dst_color_blend_factor: BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
            color_blend_op: BLEND_OP_ADD,
            src_alpha_blend_factor: if look_alpha { BLEND_FACTOR_ZERO } else { BLEND_ALPHA_SRC },
            dst_alpha_blend_factor: if look_alpha { BLEND_FACTOR_ONE_MINUS_SRC_ALPHA } else { BLEND_ALPHA_DST },
            alpha_blend_op: BLEND_OP_ADD,
            color_write_mask: COLOR_COMPONENT_R_BIT | COLOR_COMPONENT_G_BIT | COLOR_COMPONENT_B_BIT | COLOR_COMPONENT_A_BIT,
        };
        let blend = VkPipelineColorBlendStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: 0,
            logic_op_enable: FALSE,
            logic_op: LOGIC_OP_COPY,
            attachment_count: 1,
            p_attachments: &blend_att,
            blend_constants: [0.0; 4],
        };
        let info = VkGraphicsPipelineCreateInfo {
            s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: 0,
            stage_count: 2,
            p_stages: stages.as_ptr(),
            p_vertex_input_state: &vin,
            p_input_assembly_state: &assembly,
            p_tessellation_state: std::ptr::null(),
            p_viewport_state: &vstate,
            p_rasterization_state: &raster,
            p_multisample_state: &multisample,
            p_depth_stencil_state: &depth,
            p_color_blend_state: &blend,
            p_dynamic_state: &dstate as *const VkPipelineDynamicStateCreateInfo as *const u8,
            layout: layout,
            render_pass: render_pass,
            subpass: subpass,
            base_pipeline_handle: 0,
            base_pipeline_index: -1,
        };
        let mut pipe: u64 = 0;
        // SAFETY: the info and all it points to (locals above) live until the call returns
        let r = unsafe { vkCreateGraphicsPipelines(device, cache, 1, &info, std::ptr::null(), &mut pipe) };
        vk("vkCreateGraphicsPipelines", r)?;
        Ok(pipe)
    }

    // The frame's images have been made (at start-up and on every change of size; the GPU is idle): the framebuffer of the half-size
    // target, and the descriptors of that target and of the depth. Before create() has made the set, the framebuffer alone.
    pub fn frame_targets(&mut self, device: VkDevice, depth: u64) -> Result<(), String> {
        if self.low_fb == 0 {
            let views: [u64; 1] = [self.low_view];
            let info = VkFramebufferCreateInfo {
                s_type: STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO,
                p_next: std::ptr::null(),
                flags: 0,
                render_pass: self.low_pass,
                attachment_count: 1,
                p_attachments: views.as_ptr(),
                width: self.low_extent.width,
                height: self.low_extent.height,
                layers: 1,
            };
            let mut fb: u64 = 0;
            // SAFETY: the view belongs to this device and matches the render pass
            let r = unsafe { vkCreateFramebuffer(device, &info, std::ptr::null(), &mut fb) };
            vk("vkCreateFramebuffer", r)?;
            self.low_fb = fb;
            self.low_ready = false;
        }
        if self.set_count == 0 {
            return Ok(());
        }
        let infos: [VkDescriptorImageInfo; 2] = [
            VkDescriptorImageInfo { sampler: 0, image_view: depth, image_layout: IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL },
            VkDescriptorImageInfo { sampler: self.sampler, image_view: self.low_view, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL },
        ];
        for s in 0..self.set_count {
            let writes: [VkWriteDescriptorSet; 2] = [
                VkWriteDescriptorSet {
                    s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                    p_next: std::ptr::null(),
                    dst_set: self.set[s],
                    dst_binding: 0,
                    dst_array_element: 0,
                    descriptor_count: 1,
                    descriptor_type: DESCRIPTOR_TYPE_INPUT_ATTACHMENT,
                    p_image_info: &infos[0],
                    p_buffer_info: std::ptr::null(),
                    p_texel_buffer_view: std::ptr::null(),
                },
                VkWriteDescriptorSet {
                    s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                    p_next: std::ptr::null(),
                    dst_set: self.set[s],
                    dst_binding: 4,
                    dst_array_element: 0,
                    descriptor_count: 1,
                    descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
                    p_image_info: &infos[1],
                    p_buffer_info: std::ptr::null(),
                    p_texel_buffer_view: std::ptr::null(),
                },
            ];
            // SAFETY: valid device; the set is not in use (the caller's device is idle); `writes` and `infos` outlive the call
            unsafe { vkUpdateDescriptorSets(device, 2, writes.as_ptr(), 0, std::ptr::null()) };
        }
        Ok(())
    }

    // Before the frame's images go: the framebuffer of the half-size target (its image is Gpu's to free).
    pub fn drop_framebuffer(&mut self, device: VkDevice) {
        // SAFETY: the handle is 0 (a no-op) or was made from this device, which is idle
        unsafe { vkDestroyFramebuffer(device, self.low_fb, std::ptr::null()) };
        self.low_fb = 0;
    }

    // The camera and the light of the frame being started (from begin_frame): `light` is a unit vector towards the sun, `sun` its
    // colour, `ambient` the scenery's ambient share; colours are 0 to 1, display-encoded. The clouds' ambient colour is the sky's
    // (between the horizon's and the zenith's), so that whatever changes the scene's light and sky changes the clouds. near and far
    // are the camera's, for reading the depth back.
    pub fn look(&mut self, fwd: [f32; 3], right: [f32; 3], up: [f32; 3], tan: [f32; 2], eye: [f32; 3], near: f32, far: f32, light: [f32; 3], sun: [f32; 3], ambient: f32, fog: [f32; 3], fog_start: f32, fog_end: f32, sky: [f32; 3], samples: u32) {
        self.done = false;
        let cover = self.cover;
        let time = self.params[35];
        let origin = [self.params[16], self.params[17]];
        let p = &mut self.params;
        let v: [[f32; 4]; 8] = [
            [fwd[0], fwd[1], fwd[2], tan[0]],
            [right[0], right[1], right[2], tan[1]],
            [up[0], up[1], up[2], near],
            [eye[0], eye[1], eye[2], far],
            [origin[0], origin[1], cover, samples as f32],
            [light[0], light[1], light[2], if self.half { 1.0 } else { 0.0 }],
            [fog[0], fog[1], fog[2], fog_start.max(HAZE_START)],
            [0.0, 0.0, 0.0, fog_end.max(HAZE_END)],
        ];
        for i in 0..8 {
            for k in 0..4 {
                p[i * 4 + k] = v[i][k];
            }
        }
        p[32] = BASE;
        p[33] = TOP;
        p[34] = SHADOW;
        p[35] = time;
        p[36] = fog_start;
        p[37] = fog_end;
        // 1 at the scenery's usual ambient (0.6) and direct light (0.4)
        let around = 0.4 + ambient;
        let direct = (1.0 - ambient) / 0.4;
        for k in 0..3 {
            let high = (fog[k] + (sky[k] - fog[k]) * 0.35) * around;
            p[40 + k] = sun[k] * direct;
            p[44 + k] = high * AT_BASE[k];
            p[48 + k] = high * AT_TOP[k];
        }
    }

    // The sky from now on (before look()): how much of it a day without bad weather covers (None: as usual), and how far bad weather closes it,
    // 0 to 1, which is all of it.
    pub fn close(&mut self, fair: Option<f32>, closed: f32) {
        let usual = match fair { Some(v) => v.max(0.0).min(1.0), None => self.usual };
        self.cover = usual + (1.0 - usual) * closed.max(0.0).min(1.0);
    }

    // Where the renderer's origin lies in the world (renderer units, x east and z south) and the game's time in seconds: the clouds are
    // fixed to the world and drift with the wind. Before look().
    pub fn anchor(&mut self, x: f64, z: f64, time: f64) {
        self.params[16] = wrap(x, PERIOD);
        self.params[17] = wrap(z, PERIOD);
        self.params[35] = wrap(time, TIME_PERIOD);
    }

    // The frame's parameters, and the half-size march: in begin_frame, after look(), before the scene's render pass.
    pub fn record_low(&mut self, cmd: VkCommandBuffer, slot: usize) {
        let s = if slot < self.set_count { slot } else { 0 };
        // SAFETY: ubo_ptr[s] maps PARAM_BYTES bytes, which `params` is, and the last frame that read them is done (begin_frame waited)
        unsafe { std::ptr::copy_nonoverlapping(self.params.as_ptr() as *const u8, self.ubo_ptr[s], PARAM_BYTES) };
        if self.mode != 0 {
            self.record_shade(cmd, s);
        } else {
            self.shade_ready = false;
        }
        if !self.half && self.low_ready {
            return;
        }
        let area = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: self.low_extent };
        let begin = VkRenderPassBeginInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
            p_next: std::ptr::null(),
            render_pass: self.low_pass,
            framebuffer: self.low_fb,
            render_area: area,
            clear_value_count: 0,
            p_clear_values: std::ptr::null(),
        };
        let viewport = VkViewport { x: 0.0, y: 0.0, width: self.low_extent.width as f32, height: self.low_extent.height as f32, min_depth: 0.0, max_depth: 1.0 };
        // SAFETY: recording outside a render pass; the pipeline belongs to the low pass and its layout to the sets
        unsafe {
            vkCmdBeginRenderPass(cmd, &begin, SUBPASS_CONTENTS_INLINE);
            if self.half {
                vkCmdSetViewport(cmd, 0, 1, &viewport);
                vkCmdSetScissor(cmd, 0, 1, &area);
                self.bind(cmd, s, 1);
                vkCmdDraw(cmd, 3, 1, 0, 0);
            }
            vkCmdEndRenderPass(cmd);
        }
        self.low_ready = true;
    }

    // Moves on to subpass 1 and draws the clouds. Called once a frame, after everything opaque.
    pub fn record(&mut self, cmd: VkCommandBuffer, slot: usize) {
        // SAFETY: recording in subpass 0 of the two-subpass render pass; the pipeline belongs to subpass 1 and its layout to the sets
        unsafe {
            vkCmdNextSubpass(cmd, SUBPASS_CONTENTS_INLINE);
            self.bind(cmd, slot, 0);
            vkCmdDraw(cmd, 3, 1, 0, 0);
        }
        self.done = true;
    }

    // Everything but the parameter buffer and the textures, which Gpu owns. The device is idle.
    pub fn destroy(&mut self, device: VkDevice) {
        // SAFETY (each call): the handle is 0 (a no-op) or was made from this device, which is idle
        unsafe {
            vkDestroyPipeline(device, self.pipe, std::ptr::null());
            vkDestroyPipelineLayout(device, self.layout, std::ptr::null());
            vkDestroyDescriptorPool(device, self.pool, std::ptr::null());
            vkDestroyDescriptorSetLayout(device, self.set_layout, std::ptr::null());
            vkDestroyShaderModule(device, self.module, std::ptr::null());
            vkDestroyPipeline(device, self.low_pipe, std::ptr::null());
            vkDestroyShaderModule(device, self.low_module, std::ptr::null());
            for i in 0..4 {
                vkDestroyPipeline(device, self.look_pipes[i], std::ptr::null());
                vkDestroyShaderModule(device, self.look_modules[i], std::ptr::null());
            }
            vkDestroyPipeline(device, self.shade_pipe, std::ptr::null());
            vkDestroyShaderModule(device, self.shade_module, std::ptr::null());
            vkDestroyFramebuffer(device, self.shade_fb, std::ptr::null());
            vkDestroyRenderPass(device, self.shade_pass, std::ptr::null());
            self.shade_fb = 0;
            self.shade_pass = 0;
            self.shade_ready = false;
            vkDestroyPipelineLayout(device, self.look_layout, std::ptr::null());
            vkDestroyRenderPass(device, self.low_pass, std::ptr::null());
        }
    }
}

fn wrap(x: f64, period: f64) -> f32 {
    (x - (x / period).floor() * period) as f32
}

fn wrapped_delta(a: f32, b: f32, period: f64) -> f32 {
    let mut d = (a - b).abs();
    let p = period as f32;
    if d > p * 0.5 {
        d = (p - d).abs();
    }
    d
}

// ---- the noise the shader reads --------------------------------------------------------------------------------------

fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x27d4eb2d) ^ (y as u32).wrapping_mul(0x165667b1) ^ (z as u32).wrapping_mul(0x9e3779b1) ^ seed.wrapping_mul(0x85ebca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a2d39);
    h ^ (h >> 15)
}

fn unit(h: u32) -> f32 {
    ((h >> 8) as f32) / 16777216.0
}

fn modi(a: i32, n: i32) -> i32 {
    let r = a % n;
    if r < 0 {
        r + n
    } else {
        r
    }
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

// Value noise that repeats after n cells, at a point given in cells.
fn value(x: f32, y: f32, z: f32, n: i32, seed: u32) -> f32 {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let (tx, ty, tz) = (smooth(x - fx), smooth(y - fy), smooth(z - fz));
    let (x0, x1) = (modi(ix, n), modi(ix + 1, n));
    let (y0, y1) = (modi(iy, n), modi(iy + 1, n));
    let (z0, z1) = (modi(iz, n), modi(iz + 1, n));
    let a = lerp(unit(hash(x0, y0, z0, seed)), unit(hash(x1, y0, z0, seed)), tx);
    let b = lerp(unit(hash(x0, y1, z0, seed)), unit(hash(x1, y1, z0, seed)), tx);
    let c = lerp(unit(hash(x0, y0, z1, seed)), unit(hash(x1, y0, z1, seed)), tx);
    let d = lerp(unit(hash(x0, y1, z1, seed)), unit(hash(x1, y1, z1, seed)), tx);
    lerp(lerp(a, b, ty), lerp(c, d, ty), tz)
}

// The feature point of each of n^3 cells, for worley().
fn points(n: i32, seed: u32) -> Vec<[f32; 3]> {
    let mut v: Vec<[f32; 3]> = Vec::with_capacity((n * n * n) as usize);
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let h = hash(x, y, z, seed);
                v.push([unit(h), unit(h.wrapping_mul(0x9e3779b1) ^ (h >> 7)), unit(h.wrapping_mul(0x85ebca6b) ^ (h >> 11))]);
            }
        }
    }
    v
}

// Cellular noise that repeats after n cells: 1 at a feature point, falling to 0 a cell away (the inverse of the distance to the
// nearest one), which is what gives the billows.
fn worley(x: f32, y: f32, z: f32, n: i32, pts: &[[f32; 3]]) -> f32 {
    let (ix, iy, iz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let mut best: f32 = 1.0;
    for dz in -1..2 {
        for dy in -1..2 {
            for dx in -1..2 {
                let (cx, cy, cz) = (ix + dx, iy + dy, iz + dz);
                let p = pts[((modi(cz, n) * n + modi(cy, n)) * n + modi(cx, n)) as usize];
                let ex = (cx as f32) + p[0] - x;
                let ey = (cy as f32) + p[1] - y;
                let ez = (cz as f32) + p[2] - z;
                let d = ex * ex + ey * ey + ez * ez;
                if d < best {
                    best = d;
                }
            }
        }
    }
    1.0 - best.sqrt()
}

fn byte(v: f32) -> u8 {
    (v.max(0.0).min(1.0) * 255.0 + 0.5) as u8
}

// Stretches the values to fill 0 to 1.
fn stretch(v: &mut Vec<f32>) {
    let mut lo: f32 = 1.0e9;
    let mut hi: f32 = -1.0e9;
    for i in 0..v.len() {
        lo = lo.min(v[i]);
        hi = hi.max(v[i]);
    }
    let k = 1.0 / (hi - lo).max(1.0e-6);
    for i in 0..v.len() {
        v[i] = (v[i] - lo) * k;
    }
}

// The noise volume as an RGBA8 atlas of ATLAS_SIZE a side: red the broad billows (cells of an eighth and a sixteenth... of the period),
// green finer ones, blue soft noise without cells (the ice of the high clouds, the frayed edges). Slice z is the tile (z % 8, z / 8); each tile repeats its neighbour across its one-texel border, so that
// linear filtering wraps.
pub fn noise_atlas() -> Vec<u8> {
    let n = VOLUME_N;
    let p4 = points(4, 11);
    let p8 = points(8, 12);
    let p16 = points(16, 13);
    let mut broad: Vec<f32> = Vec::with_capacity(n * n * n);
    let mut fine: Vec<f32> = Vec::with_capacity(n * n * n);
    let mut wisp: Vec<f32> = Vec::with_capacity(n * n * n);
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let u = ((x as f32) + 0.5) / (n as f32);
                let v = ((y as f32) + 0.5) / (n as f32);
                let w = ((z as f32) + 0.5) / (n as f32);
                let w4 = worley(u * 4.0, v * 4.0, w * 4.0, 4, &p4);
                let w8 = worley(u * 8.0, v * 8.0, w * 8.0, 8, &p8);
                let w16 = worley(u * 16.0, v * 16.0, w * 16.0, 16, &p16);
                let soft = value(u * 8.0, v * 8.0, w * 8.0, 8, 21);
                broad.push(0.55 * w4 + 0.27 * w8 + 0.18 * soft);
                fine.push(0.6 * w8 + 0.4 * w16);
                wisp.push(0.50 * value(u * 4.0, v * 4.0, w * 4.0, 4, 22) + 0.32 * soft + 0.18 * value(u * 16.0, v * 16.0, w * 16.0, 16, 23));
            }
        }
    }
    stretch(&mut broad);
    stretch(&mut fine);
    stretch(&mut wisp);
    let side = ATLAS_SIZE;
    let tile = n + 2;
    let mut out: Vec<u8> = vec![0u8; side * side * 4];
    for z in 0..n {
        let (tx, ty) = ((z % 8) * tile, (z / 8) * tile);
        for y in 0..tile {
            for x in 0..tile {
                let sx = (x + n - 1) % n;
                let sy = (y + n - 1) % n;
                let i = (z * n + sy) * n + sx;
                let o = ((ty + y) * side + tx + x) * 4;
                out[o] = byte(broad[i]);
                out[o + 1] = byte(fine[i]);
                out[o + 2] = byte(wisp[i]);
                out[o + 3] = 255;
            }
        }
    }
    out
}

// One heap of cloud on the weather map: a place, a radius (both as shares of the map's side) and how strong it is.
struct Lobe {
    x: f32,
    y: f32,
    r: f32,
    top: f32,
    tall: f32, // how high it may grow, 0 to 1: a cloud is seldom taller than it is wide
}

// The groups of heaps: a few large ones with heads of unequal size on one shelf, more middling ones, and many small clouds by themselves. They
// stand where a broad field leaves room, so that there are crowds of cloud and wide open sky.
fn lobes() -> Vec<Lobe> {
    let mut out: Vec<Lobe> = Vec::new();
    // how many are tried, how large they are (units), how many heads they have, how much of the broad field they need
    let kinds: [(i32, f32, f32, i32, f32); 3] = [(26, 150.0, 230.0, 9, 0.50), (90, 70.0, 130.0, 5, 0.40), (210, 28.0, 60.0, 2, 0.28)];
    for k in 0..3 {
        let (count, small, large, heads, needs) = kinds[k];
        let seed = 700 + k as u32 * 10;
        for i in 0..count {
            let x = unit(hash(i, 1, 0, seed));
            let y = unit(hash(i, 2, 0, seed));
            if value(x * 5.0, y * 5.0, 0.0, 5, 41) < needs {
                continue;
            }
            let u = unit(hash(i, 3, 0, seed));
            let r = (small + (large - small) * u * u) / (PERIOD as f32);
            // the shelf is longer one way: a unit vector from a point in a square
            let ax = unit(hash(i, 4, 0, seed)) - 0.5;
            let ay = unit(hash(i, 5, 0, seed)) - 0.5;
            let l = (ax * ax + ay * ay).sqrt().max(0.05);
            let (ax, ay) = (ax / l, ay / l);
            for j in 0..heads {
                let along = (unit(hash(i, 6, j, seed)) - 0.5) * 2.4 * r;
                let aside = (unit(hash(i, 7, j, seed)) - 0.5) * 1.1 * r;
                let v = unit(hash(i, 8, j, seed));
                let size = r * (0.34 + 0.50 * v * v);
                let near = 1.0 - 0.45 * (along.abs() / (1.2 * r));
                out.push(Lobe { x: x + ax * along - ay * aside, y: y + ay * along + ax * aside, r: size, top: near * (0.55 + 0.45 * u.max(0.4)), tall: (r * (PERIOD as f32) / 190.0 * (0.55 + 0.75 * v)).min(1.0) });
            }
        }
    }
    out
}

// The weather map, RGBA8 of WEATHER_N + 2 a side (a wrapping border): red the cover (spread evenly over 0 to 1, so that the texels above
// 1 - c are a fraction c of the ground), green how tall the cloud there may grow, blue the largest red within SKIP texels (where that is
// under the threshold, the shader steps over the empty air), alpha the cells of the middle deck.
pub fn weather_map() -> Vec<u8> {
    let n = WEATHER_N;
    let p = points(56, 32);
    let p2 = points(48, 33);
    let mut heap: Vec<f32> = vec![0.0; n * n];
    let mut tops: Vec<f32> = vec![0.0; n * n];
    for l in lobes().iter() {
        let reach = (l.r * 1.6 * (n as f32)) as i32 + 1;
        let cx = (l.x * (n as f32)) as i32;
        let cy = (l.y * (n as f32)) as i32;
        for dy in -reach..(reach + 1) {
            for dx in -reach..(reach + 1) {
                let ex = ((cx + dx) as f32 + 0.5) / (n as f32) - l.x;
                let ey = ((cy + dy) as f32 + 0.5) / (n as f32) - l.y;
                let d = (ex * ex + ey * ey).sqrt() / (l.r * 1.6);
                if d >= 1.0 {
                    continue;
                }
                let i = (modi(cy + dy, n as i32) as usize) * n + modi(cx + dx, n as i32) as usize;
                let v = (1.0 - d * d) * l.top;
                // heads that touch grow together
                heap[i] = heap[i] + v - heap[i] * v;
                tops[i] = tops[i].max(l.tall * (1.0 - d * d * d));
            }
        }
    }
    let mut cover: Vec<f32> = Vec::with_capacity(n * n);
    let mut tall: Vec<f32> = Vec::with_capacity(n * n);
    let mut cells: Vec<f32> = Vec::with_capacity(n * n);
    for y in 0..n {
        for x in 0..n {
            let u = ((x as f32) + 0.5) / (n as f32);
            let v = ((y as f32) + 0.5) / (n as f32);
            let big = value(u * 5.0, v * 5.0, 0.0, 5, 41); // where the crowds of cloud are
            let mid = value(u * 24.0, v * 24.0, 0.0, 24, 42);
            let small = value(u * 56.0, v * 56.0, 0.0, 56, 43);
            let lump = worley(u * 56.0, v * 56.0, 0.5, 56, &p);
            let i = y * n + x;
            cover.push(heap[i] + 0.16 * big + 0.10 * mid + 0.04 * small + 0.05 * lump);
            tall.push(tops[i] + 0.12 * mid);
            // rows of cells, bent, with thin places and holes
            let bend = 0.018 * (mid - 0.5);
            let fine = worley((u + bend) * 48.0, (v - bend) * 48.0, 0.5, 48, &p2);
            let holes = 0.6 * value(u * 9.0, v * 9.0, 0.0, 9, 45) + 0.4 * value(u * 20.0, v * 20.0, 0.0, 20, 46);
            cells.push(0.55 * fine + 0.75 * holes);
        }
    }
    stretch(&mut cells);
    stretch(&mut tall);
    equalize(&mut cover);
    // spread evenly, a small cloud's edge is a cliff: too steep for the billows to shape, and thinner than the march's steps
    soften(&mut cover, n);
    soften(&mut cover, n);
    let skip: usize = SKIP;
    let mut wide: Vec<f32> = vec![0.0; n * n];
    let mut far: Vec<f32> = vec![0.0; n * n];
    for y in 0..n {
        for x in 0..n {
            let mut m: f32 = 0.0;
            for k in 0..(2 * skip + 1) {
                m = m.max(cover[y * n + (x + n + k - skip) % n]);
            }
            wide[y * n + x] = m;
        }
    }
    for y in 0..n {
        for x in 0..n {
            let mut m: f32 = 0.0;
            for k in 0..(2 * skip + 1) {
                m = m.max(wide[((y + n + k - skip) % n) * n + x]);
            }
            far[y * n + x] = m;
        }
    }
    let side = n + 2;
    let mut out: Vec<u8> = vec![0u8; side * side * 4];
    for y in 0..side {
        for x in 0..side {
            let i = ((y + n - 1) % n) * n + (x + n - 1) % n;
            let o = (y * side + x) * 4;
            out[o] = byte(cover[i]);
            out[o + 1] = byte(tall[i]);
            out[o + 2] = byte(far[i]);
            out[o + 3] = byte(cells[i]);
        }
    }
    out
}

pub const SKIP: usize = 16; // texels: the reach of the blue channel (cloud.frag's CLEAR_REACH plus wind-shear, warp, dual weather sample and filter margin)

// Every value becomes the mean of the 3 x 3 round it (the map wraps).
fn soften(v: &mut Vec<f32>, n: usize) {
    let old: Vec<f32> = v.clone();
    for y in 0..n {
        for x in 0..n {
            let mut sum: f32 = 0.0;
            for j in 0..3 {
                for i in 0..3 {
                    sum += old[((y + n + j - 1) % n) * n + (x + n + i - 1) % n];
                }
            }
            v[y * n + x] = sum / 9.0;
        }
    }
}

// Replaces every value by its rank, 0 to 1 (by a histogram of 4096 steps).
fn equalize(v: &mut Vec<f32>) {
    stretch(v);
    let steps: usize = 4096;
    let mut count: Vec<u32> = vec![0; steps];
    for i in 0..v.len() {
        count[((v[i] * ((steps - 1) as f32)) as usize).min(steps - 1)] += 1;
    }
    let mut below: Vec<f32> = vec![0.0; steps];
    let mut sum: u32 = 0;
    for k in 0..steps {
        below[k] = ((sum as f32) + 0.5 * (count[k] as f32)) / (v.len() as f32);
        sum += count[k];
    }
    for i in 0..v.len() {
        v[i] = below[((v[i] * ((steps - 1) as f32)) as usize).min(steps - 1)];
    }
}
