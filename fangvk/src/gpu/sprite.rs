// fangvk::gpu::sprite - pictures drawn texel by texel: sprites over the finished scene and triangles in it, for rattlib. A program
// that makes no picture never comes here: the pipelines are made by the first picture_create. They draw in the plain render pass, so
// they are not for the richer look (FANG_VK_LOOK=1).

use super::*;

const PICTURES: u32 = 1024; // how many there can be
const PUSH_BYTES: u32 = 80; // a matrix and four numbers (picture.vert)
const PICTURE_VERTEX_BYTES: usize = 64;

// A corner of a picture: `pos` in the renderer's space (a shape) or in frame pixels, z 0 (a sprite). For a shape, `uv` is the corner's
// place in the picture, in its pixels. For a sprite, pixel (x, y) reads (uv.0 + map.0 * x + map.1 * y, uv.1 + map.2 * x + map.3 * y),
// the same at all its corners. `rect` u0, v0, u1, v1: a sprite draws nothing outside it, a triangle holds the place inside it and
// then repeats the picture. `color` multiplies the picture's colour.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PictureVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub rect: [f32; 4],
    pub color: [f32; 3],
    pub map: [f32; 4],
}

pub struct Sprites {
    modules: [u64; 2],
    set_layout: u64,
    layout: u64,
    pool: u64,
    pipes: [u64; 2], // 0: in the scene, with depth; 1: over it
    sets: Vec<u64>,  // one per picture
}

impl Sprites {
    pub fn off() -> Sprites {
        Sprites { modules: [0; 2], set_layout: 0, layout: 0, pool: 0, pipes: [0; 2], sets: Vec::new() }
    }
}

impl Gpu {
    // A picture of width x height RGBA8 pixels, rows from the top; its number, from 0, is what picture_draw_* take. Between frames.
    pub fn picture_create(&mut self, width: i32, height: i32, rgba: &[u8]) -> Result<usize, String> {
        if self.in_frame {
            return Err("picture_create called inside a frame".to_string());
        }
        if self.post.on {
            return Err("pictures are not drawn with FANG_VK_LOOK=1: unset it".to_string());
        }
        if self.sprites.pipes[0] == 0 {
            self.sprite_pipelines()?;
        }
        if self.sprites.sets.len() >= PICTURES as usize {
            return Err(format!("more than {} pictures", PICTURES));
        }
        let texture = self.texture_create(width, height, FORMAT_R8G8B8A8_UNORM)?;
        self.texture_upload(texture, rgba)?;
        let layouts: [u64; 1] = [self.sprites.set_layout];
        let ai = VkDescriptorSetAllocateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, p_next: null(), descriptor_pool: self.sprites.pool, descriptor_set_count: 1, p_set_layouts: layouts.as_ptr() };
        let mut set: u64 = 0;
        // SAFETY: valid device; the pool has room (counted above), `layouts` outlives the call
        let r = unsafe { vkAllocateDescriptorSets(self.device, &ai, &mut set) };
        vk("vkAllocateDescriptorSets", r)?;
        // texelFetch takes no notice of the sampler
        let info = VkDescriptorImageInfo { sampler: self.sampler, image_view: self.textures[texture].view, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL };
        let write = VkWriteDescriptorSet {
            s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
            p_next: null(),
            dst_set: set,
            dst_binding: 0,
            dst_array_element: 0,
            descriptor_count: 1,
            descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
            p_image_info: &info,
            p_buffer_info: null(),
            p_texel_buffer_view: null(),
        };
        // SAFETY: valid device; the set is new and not in use; `write` and `info` outlive the call
        unsafe { vkUpdateDescriptorSets(self.device, 1, &write, 0, null()) };
        self.sprites.sets.push(set);
        Ok(self.sprites.sets.len() - 1)
    }

    // Triangles that wear picture `id`, in the scene: tested against its depth and writing it. Inside a frame, before any overlay.
    pub fn picture_draw_world(&mut self, id: usize, verts: &[PictureVertex]) -> bool {
        let mut push = [0.0f32; 20];
        for i in 0..16 {
            push[i] = self.frame_pc[i];
        }
        self.picture_draw(0, id, &push, verts)
    }

    // Sprites over the picture, corners in frame pixels. They keep their order with hud_rect: what was added before is drawn first.
    pub fn picture_draw_overlay(&mut self, id: usize, verts: &[PictureVertex]) -> bool {
        if !self.in_frame {
            return false;
        }
        self.record_overlay();
        let mut push = [0.0f32; 20];
        push[0] = 2.0 / (self.width as f32);
        push[5] = -2.0 / (self.height as f32);
        push[10] = 1.0;
        push[12] = -1.0;
        push[13] = 1.0;
        push[15] = 1.0;
        push[16] = 1.0;
        self.picture_draw(1, id, &push, verts)
    }

    fn picture_draw(&mut self, which: usize, id: usize, push: &[f32; 20], verts: &[PictureVertex]) -> bool {
        if !self.in_frame || self.post.on || id >= self.sprites.sets.len() || verts.is_empty() {
            return false;
        }
        let bytes = verts.len() * PICTURE_VERTEX_BYTES;
        if self.dyn_cursor + bytes > DYNAMIC_BYTES {
            self.dynamic_overflow = true;
            return false;
        }
        // SAFETY: dyn_ptr maps DYNAMIC_BYTES bytes and the range [cursor, cursor + bytes) is inside them
        unsafe { std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, self.dyn_ptr.add(self.dyn_cursor), bytes) };
        let offs: [u64; 1] = [self.dyn_cursor as u64];
        let bufs: [u64; 1] = [self.dyn_buf];
        let sets: [u64; 1] = [self.sprites.sets[id]];
        // SAFETY: recording inside the render pass; the pipeline belongs to it and its layout to the set and the constants, which are
        // PUSH_BYTES long; the vertices were just written
        unsafe {
            vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.sprites.pipes[which]);
            vkCmdBindDescriptorSets(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.sprites.layout, 0, 1, sets.as_ptr(), 0, std::ptr::null());
            vkCmdPushConstants(self.cmd, self.sprites.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, PUSH_BYTES, push.as_ptr() as *const u8);
            vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, verts.len() as u32, 1, 0, 0);
        }
        self.dyn_cursor += (bytes + 15) & !15usize;
        self.bound_pipe = u32::MAX; // the next scenery draw binds its own pipeline again
        self.stats.draws += 1;
        self.stats.triangles += (verts.len() / 3) as u32;
        true
    }

    fn sprite_pipelines(&mut self) -> Result<(), String> {
        self.sprites.modules[0] = self.shader_module(&spv::PICTURE_VERT)?;
        self.sprites.modules[1] = self.shader_module(&spv::PICTURE_FRAG)?;

        let bindings: [VkDescriptorSetLayoutBinding; 1] = [VkDescriptorSetLayoutBinding { binding: 0, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() }];
        let sl = VkDescriptorSetLayoutCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, p_next: null(), flags: 0, binding_count: 1, p_bindings: bindings.as_ptr() };
        let mut set_layout: u64 = 0;
        // SAFETY: valid device; `bindings` outlives the call
        let r = unsafe { vkCreateDescriptorSetLayout(self.device, &sl, null(), &mut set_layout) };
        vk("vkCreateDescriptorSetLayout", r)?;
        self.sprites.set_layout = set_layout;

        let range = VkPushConstantRange { stage_flags: SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, offset: 0, size: PUSH_BYTES };
        let layouts: [u64; 1] = [set_layout];
        let li = VkPipelineLayoutCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            p_next: null(),
            flags: 0,
            set_layout_count: 1,
            p_set_layouts: layouts.as_ptr(),
            push_constant_range_count: 1,
            p_push_constant_ranges: &range,
        };
        let mut layout: u64 = 0;
        // SAFETY: valid device; `li`, `layouts` and `range` outlive the call
        let r = unsafe { vkCreatePipelineLayout(self.device, &li, null(), &mut layout) };
        vk("vkCreatePipelineLayout", r)?;
        self.sprites.layout = layout;

        let size = VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: PICTURES };
        let pi = VkDescriptorPoolCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, p_next: null(), flags: 0, max_sets: PICTURES, pool_size_count: 1, p_pool_sizes: &size };
        let mut pool: u64 = 0;
        // SAFETY: valid device; `pi` and `size` outlive the call
        let r = unsafe { vkCreateDescriptorPool(self.device, &pi, null(), &mut pool) };
        vk("vkCreateDescriptorPool", r)?;
        self.sprites.pool = pool;

        let entry = b"main\0".as_ptr();
        let stages: [VkPipelineShaderStageCreateInfo; 2] = [
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_VERTEX_BIT, module: self.sprites.modules[0], p_name: entry, p_specialization_info: null() },
            VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_FRAGMENT_BIT, module: self.sprites.modules[1], p_name: entry, p_specialization_info: null() },
        ];
        let binding = VkVertexInputBindingDescription { binding: 0, stride: PICTURE_VERTEX_BYTES as u32, input_rate: VERTEX_INPUT_RATE_VERTEX };
        let attrs: [VkVertexInputAttributeDescription; 5] = [
            VkVertexInputAttributeDescription { location: 0, binding: 0, format: FORMAT_R32G32B32_SFLOAT, offset: 0 },
            VkVertexInputAttributeDescription { location: 1, binding: 0, format: FORMAT_R32G32_SFLOAT, offset: 12 },
            VkVertexInputAttributeDescription { location: 2, binding: 0, format: FORMAT_R32G32B32A32_SFLOAT, offset: 20 },
            VkVertexInputAttributeDescription { location: 3, binding: 0, format: FORMAT_R32G32B32_SFLOAT, offset: 36 },
            VkVertexInputAttributeDescription { location: 4, binding: 0, format: FORMAT_R32G32B32A32_SFLOAT, offset: 48 },
        ];
        let vin = VkPipelineVertexInputStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            vertex_binding_description_count: 1,
            p_vertex_binding_descriptions: &binding,
            vertex_attribute_description_count: 5,
            p_vertex_attribute_descriptions: attrs.as_ptr(),
        };
        let assembly = VkPipelineInputAssemblyStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, p_next: null(), flags: 0, topology: PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, primitive_restart_enable: FALSE };
        // viewport and scissor are dynamic; these values are placeholders
        let viewport = VkViewport { x: 0.0, y: 0.0, width: self.width as f32, height: self.height as f32, min_depth: 0.0, max_depth: 1.0 };
        let scissor = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: self.width as u32, height: self.height as u32 } };
        let vstate = VkPipelineViewportStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, p_next: null(), flags: 0, viewport_count: 1, p_viewports: &viewport, scissor_count: 1, p_scissors: &scissor };
        let states: [u32; 2] = [DYNAMIC_STATE_VIEWPORT, DYNAMIC_STATE_SCISSOR];
        let dynamic = VkPipelineDynamicStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, p_next: null(), flags: 0, dynamic_state_count: 2, p_dynamic_states: states.as_ptr() };
        let raster = VkPipelineRasterizationStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            depth_clamp_enable: FALSE,
            rasterizer_discard_enable: FALSE,
            polygon_mode: POLYGON_MODE_FILL,
            cull_mode: CULL_MODE_NONE, // only triangles that face the eye are given
            front_face: FRONT_FACE_COUNTER_CLOCKWISE,
            depth_bias_enable: FALSE,
            depth_bias_constant_factor: 0.0,
            depth_bias_clamp: 0.0,
            depth_bias_slope_factor: 0.0,
            line_width: 1.0,
        };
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
        let keep = VkStencilOpState { fail_op: STENCIL_OP_KEEP, pass_op: STENCIL_OP_KEEP, depth_fail_op: STENCIL_OP_KEEP, compare_op: COMPARE_OP_ALWAYS, compare_mask: 0, write_mask: 0, reference: 0 };
        // reversed depth, as the scenery's; the sprites neither test nor write it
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
        let mut over = depth;
        over.depth_test_enable = FALSE;
        over.depth_write_enable = FALSE;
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
        let blend = VkPipelineColorBlendStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, p_next: null(), flags: 0, logic_op_enable: FALSE, logic_op: LOGIC_OP_COPY, attachment_count: 1, p_attachments: &att, blend_constants: [0.0; 4] };
        let base = VkGraphicsPipelineCreateInfo {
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
            p_multisample_state: &samples,
            p_depth_stencil_state: &depth,
            p_color_blend_state: &blend,
            p_dynamic_state: &dynamic as *const VkPipelineDynamicStateCreateInfo as *const u8,
            layout: layout,
            render_pass: self.render_pass,
            subpass: 0,
            base_pipeline_handle: 0,
            base_pipeline_index: -1,
        };
        let mut infos: [VkGraphicsPipelineCreateInfo; 2] = [base; 2];
        infos[1].p_depth_stencil_state = &over;
        let mut pipes = [0u64; 2];
        // SAFETY: the infos and all they point to (locals above) live until the call returns; `pipes` has room for two
        let r = unsafe { vkCreateGraphicsPipelines(self.device, self.pipeline_cache, 2, infos.as_ptr(), null(), pipes.as_mut_ptr()) };
        // a failed call may still have made one of them
        self.sprites.pipes = pipes;
        vk("vkCreateGraphicsPipelines", r)
    }

    // Releases the pipelines (the device is idle; the images go with the other textures).
    pub(super) fn destroy_sprites(&mut self) {
        let d = self.device;
        // SAFETY (each call below): the handle is either 0 (a no-op) or was created from this device, which is idle
        unsafe {
            for i in 0..2 {
                vkDestroyPipeline(d, self.sprites.pipes[i], null());
                vkDestroyShaderModule(d, self.sprites.modules[i], null());
            }
            vkDestroyPipelineLayout(d, self.sprites.layout, null());
            vkDestroyDescriptorPool(d, self.sprites.pool, null());
            vkDestroyDescriptorSetLayout(d, self.sprites.set_layout, null());
        }
        self.sprites = Sprites::off();
    }
}
