// fangvk::gpu::post - what the richer look (FANG_VK_LOOK=1) does to the picture after the scene is drawn, and its overlay. Off with the
// look, and then nothing here runs and every frame is what it was.
//
// With the look on, the scene is drawn by the same pipelines into a pass of its own (same formats and samples, so they fit): the colour
// is resolved into `scene` and the depth is kept. When the frame ends, full-screen passes follow:
//   1. the depth as a distance, one value a pixel (post_depth.frag);
//   2. ambient occlusion from it at half the size, then a blur along x and one along y (post_ao.frag, post_blur.frag);
//   3. what glows (the scene's alpha says: the sun and its glints) at a quarter of the size, blurred twice (post_bright, post_bloom);
//   4. the finished picture in the usual colour image (post_compose.frag: the shade, the glow, the colour grade), and over it the
//      overlay (text.vert, text.frag), so that readback and the blit to a window are what they were.
// With a render scale under 100 (Gpu::set_render_scale) the scene and 1 to 3 are smaller than the frame: 4 then goes into an image of that size, is
// brought up along its edges (post_easu.frag) and sharpened (post_rcas.frag) into the colour image, and the overlay is as fine as ever.
// Edges are smoothed by the scene's multisampling (4x unless FANG_VK_MSAA says otherwise), before any of this.
// GpuOptions switches a part off.
//
// The overlay is flat rectangles: hud_label's letters are fang's 5 x 7 font, as without the look, with a rim; hud_words has a finer font of its
// own (faces.rs), with a thin one.

use super::*;
use crate::faces;

const RIM: f32 = 0.7; // how dark the rim of hud_words is

const MODS: usize = 13;
const M_VERT: usize = 0;
const M_TEXT_VERT: usize = 11;
const M_TEXT_FRAG: usize = 12;

// the pipelines; the fragment module of pipeline k (below P_SMALL) is k + 1
const PIPES: usize = 12;
const P_DIST: usize = 0;
const P_AO: usize = 1;
const P_BLUR: usize = 2;
const P_BRIGHT: usize = 3;
const P_BLOOM: usize = 4;
const P_COMPOSE: usize = 5;
const P_GI: usize = 6;
const P_GI_BLUR: usize = 7;
const P_EASU: usize = 8;
const P_RCAS: usize = 9;
const P_SMALL: usize = 10; // P_COMPOSE into the smaller picture
const P_TEXT: usize = 11;

// the images, and their framebuffers
const IMAGES: usize = 10;
const SCENE: usize = 0; // the scene's size ("full" here), RGBA16F: linear HDR scene (alpha: ambient_share for ambient-only AO)
const DIST: usize = 1; // full size, R32F
const AO_A: usize = 2; // half size, RGBA8: .r = GTAO, .g = contact shadow
const AO_B: usize = 3;
const GLOW_A: usize = 4; // a quarter size, RGBA16F: linear HDR bloom
const GLOW_B: usize = 5;
const GI_A: usize = 6; // a quarter size, RGBA16F: linear HDR SSGI color-bleed
const GI_B: usize = 7;
const SMALL: usize = 8; // the finished picture at the scene's size, where that is not the frame's (else one pixel)
const RAISED: usize = 9; // and at the frame's, before it is sharpened

// one descriptor set for what each draw reads
const SETS: usize = 13;
const S_DEPTH: usize = 0;
const S_AO: usize = 1;
const S_BLUR_X: usize = 2;
const S_BLUR_Y: usize = 3;
const S_BRIGHT: usize = 4;
const S_BLOOM_X: usize = 5;
const S_BLOOM_Y: usize = 6;
const S_COMPOSE: usize = 7;
const S_GI: usize = 8;
const S_GI_BLUR_X: usize = 9;
const S_GI_BLUR_Y: usize = 10;
const S_EASU: usize = 11;
const S_RCAS: usize = 12;

const SHARP: f32 = 0.87; // post_rcas.frag's: 1 is all there is (0.2 of a stop less, as AMD's own sample has it)

const BINDINGS: usize = 5;
const POST_PUSH_BYTES: u32 = 80; // cam, size, v, tone, sun_view (see the shaders)
const TEXT_VERTEX_BYTES: usize = 12;
const TEXT_MAX_VERTICES: usize = 150000;
const TOP_VERTICES: usize = 90000; // and so many more for what lies over everything (hud_top): fifteen lines of a console right across the frame

#[repr(C)]
#[derive(Clone, Copy)]
struct TextVertex {
    pos: [f32; 2],
    color: [u8; 4],
}

pub struct Post {
    pub on: bool,
    pub(super) hdr: bool,
    pub(super) scales: bool, // the scene has a pass of its own here, so it may be smaller than the frame
    depth_usage: u32, // IMAGE_USAGE_SAMPLED_BIT if the scene's depth can be read (else no ambient occlusion)
    ao: bool,
    bloom: bool,
    grade: bool,
    ao_ready: bool,
    bloom_ready: bool,
    image: [u64; IMAGES],
    mem: [u64; IMAGES],
    view: [u64; IMAGES],
    target: [u64; IMAGES], // framebuffers (none for SCENE: see scene_fb)
    size: [(i32, i32); IMAGES],
    msaa_image: u64,
    msaa_mem: u64,
    msaa_view: u64,
    depth_view: u64, // the depth aspect of the scene's depth image
    ao_format: u32,
    pub(super) scene_pass: u64,
    scene_fb: u64,
    pass_dist: u64,
    pass_ao: u64,
    pass_rgba: u64,
    pass_hdr: u64,
    pass_final: u64,
    final_fb: u64,
    nearest: u64,
    linear: u64,
    set_layout: u64,
    layout: u64,
    pool: u64,
    sets: [u64; SETS],
    modules: [u64; MODS],
    pipes: [u64; PIPES],
    verts: Vec<TextVertex>,
    room: usize, // how many vertices the overlay may have by now
    cam: [f32; 4], // of the frame being recorded: near, far, the tangents of half the field of view
    tone: [f32; 4], // exposure, night, shadow_strength, ssgi_strength
    sun_view: [f32; 4], // unit sun dir in eye space (x right, y up, z ahead), w = contact shadow active
    lens: [f32; 2], // set_lens
    letters: Vec<Vec<Vec<Piece>>>, // hud_words's, cut into rectangles when they are first drawn: by font and size of pixel, by letter
}

// A rectangle of a letter or of the rim round it, in pixels from the letter's top left.
#[derive(Clone, Copy)]
struct Piece {
    x: i16,
    y: i16,
    w: i16,
    h: i16,
    rim: bool,
}

const LARGEST: i32 = 12; // pixels of the frame to one of a font of hud_words's

// The rectangles of a letter whose pixels are `k` wide and high, first those of its rim, which is one pixel of the frame.
fn cut_letter(face: &faces::Face, letter: usize, k: i32) -> Vec<Piece> {
    let (wide, rows) = &face.letters[letter];
    let k = k as usize;
    let (w, h) = ((*wide as usize) * k + 2, face.rows * k + 2);
    let lit = |x: usize, y: usize| x > 0 && y > 0 && x < w - 1 && y < h - 1 && (rows[(y - 1) / k] >> ((x - 1) / k)) & 1 != 0;
    let mut kinds = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            if lit(x, y) {
                kinds[y * w + x] = 2;
                continue;
            }
            for (a, b) in [(0i32, 1i32), (0, -1), (1, 0), (-1, 0), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (p, q) = (x as i32 + a, y as i32 + b);
                if p >= 0 && q >= 0 && lit(p as usize, q as usize) {
                    kinds[y * w + x] = 1;
                }
            }
        }
    }
    let mut out: Vec<Piece> = Vec::new();
    for kind in 1..3u8 {
        for y in 0..h {
            let mut x = 0;
            while x < w {
                if kinds[y * w + x] != kind {
                    x += 1;
                    continue;
                }
                let from = x;
                while x < w && kinds[y * w + x] == kind {
                    x += 1;
                }
                // the same stretch just above is one rectangle with this
                let mut joined = false;
                for p in out.iter_mut() {
                    if p.rim == (kind == 1) && p.x == from as i16 - 1 && p.w == (x - from) as i16 && p.y + p.h == y as i16 - 1 {
                        p.h += 1;
                        joined = true;
                        break;
                    }
                }
                if !joined {
                    out.push(Piece { x: from as i16 - 1, y: y as i16 - 1, w: (x - from) as i16, h: 1, rim: kind == 1 });
                }
            }
        }
    }
    out
}

impl Post {
    pub fn off() -> Post {
        Post {
            on: false,
            hdr: false,
            scales: false,
            depth_usage: 0,
            ao: false,
            bloom: false,
            grade: false,
            ao_ready: false,
            bloom_ready: false,
            image: [0u64; IMAGES],
            mem: [0u64; IMAGES],
            view: [0u64; IMAGES],
            target: [0u64; IMAGES],
            size: [(0, 0); IMAGES],
            msaa_image: 0,
            msaa_mem: 0,
            msaa_view: 0,
            depth_view: 0,
            ao_format: FORMAT_R8G8B8A8_UNORM,
            scene_pass: 0,
            scene_fb: 0,
            pass_dist: 0,
            pass_ao: 0,
            pass_rgba: 0,
            pass_hdr: 0,
            pass_final: 0,
            final_fb: 0,
            nearest: 0,
            linear: 0,
            set_layout: 0,
            layout: 0,
            pool: 0,
            sets: [0u64; SETS],
            modules: [0u64; MODS],
            pipes: [0u64; PIPES],
            verts: Vec::new(),
            room: TEXT_MAX_VERTICES,
            cam: [0.0; 4],
            tone: [0.47, 0.0, 1.0, 0.0],
            sun_view: [0.0, 0.0, 1.0, 0.0],
            lens: [0.0, 0.0],
            letters: Vec::new(),
        }
    }

    // What the scene's depth image has to be made for besides being drawn into.
    pub fn depth_usage(&self) -> u32 {
        self.depth_usage
    }
}

fn shader_stage(kind: u32, module: u64) -> VkPipelineShaderStageCreateInfo {
    VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: kind, module: module, p_name: b"main\0".as_ptr(), p_specialization_info: null() }
}

impl Gpu {
    // Before the frame's images are made: with the look on, can the depth be read by a shader at this many samples?
    pub(super) fn post_prepare(&mut self) {
        self.post.depth_usage = 0;
        self.post.hdr = false;
        let look = match self.opts.look {
            Some(v) => v,
            None => match std::env::var("FANG_VK_LOOK") {
                Ok(v) => v == "1",
                Err(_) => false,
            },
        };
        self.post.scales = look;
        if !look {
            return;
        }
        self.post.hdr = true;
        let mut p = VkImageFormatProperties { max_extent: extent3(0, 0), max_mip_levels: 0, max_array_layers: 0, sample_counts: 0, max_resource_size: 0 };
        // SAFETY: valid physical device and out pointer
        let r = unsafe { vkGetPhysicalDeviceImageFormatProperties(self.phys, self.depth_format, IMAGE_TYPE_2D, IMAGE_TILING_OPTIMAL, IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT | IMAGE_USAGE_SAMPLED_BIT, 0, &mut p) };
        if r == SUCCESS && p.sample_counts & self.samples != 0 {
            self.post.depth_usage = IMAGE_USAGE_SAMPLED_BIT;
        } else {
            eprintln!("fangvk: this device cannot read a {}x depth image in a shader: no ambient occlusion", self.samples);
        }
    }

    // Everything of the post passes that lives as long as the renderer, then what has the frame's size.
    pub(super) fn create_post(&mut self) -> Result<(), String> {
        self.post.ao = self.post.depth_usage != 0 && match self.opts.ao { Some(v) => v, None => true };
        self.post.bloom = match self.opts.bloom { Some(v) => v, None => true };
        self.post.grade = match self.opts.grade { Some(v) => v, None => true };

        self.post.ao_format = FORMAT_R8G8B8A8_UNORM;
        self.post.nearest = self.post_sampler(FILTER_NEAREST)?;
        self.post.linear = self.post_sampler(FILTER_LINEAR)?;
        self.post.scene_pass = self.post_scene_pass()?;
        self.post.pass_dist = self.post_color_pass(FORMAT_R32_SFLOAT, IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL)?;
        self.post.pass_ao = self.post_color_pass(self.post.ao_format, IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL)?;
        self.post.pass_rgba = self.post_color_pass(FORMAT_R8G8B8A8_UNORM, IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL)?;
        self.post.pass_hdr = self.post_color_pass(FORMAT_R16G16B16A16_SFLOAT, IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL)?;
        self.post.pass_final = self.post_color_pass(FORMAT_R8G8B8A8_UNORM, IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL)?;
        self.post_sets()?;
        self.post_pipelines()?;
        self.create_post_targets()?;
        self.post.on = true;
        eprintln!(
            "fangvk: after the scene: ambient occlusion {}, glow {}, colour grade {}",
            if self.post.ao { "on" } else { "off" },
            if self.post.bloom { "on" } else { "off" },
            if self.post.grade { "on" } else { "off" }
        );
        Ok(())
    }

    fn post_sampler(&mut self, filter: u32) -> Result<u64, String> {
        let info = VkSamplerCreateInfo {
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
            compare_enable: FALSE,
            compare_op: COMPARE_OP_ALWAYS,
            min_lod: 0.0,
            max_lod: 0.0,
            border_color: BORDER_COLOR_FLOAT_TRANSPARENT_BLACK,
            unnormalized_coordinates: FALSE,
        };
        let mut s: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateSampler(self.device, &info, null(), &mut s) };
        vk("vkCreateSampler", r)?;
        Ok(s)
    }

    // The scene's pass: the attachments, subpass and dependencies of the usual one (so that the scenery's pipelines fit it), but what it
    // draws is kept to be read: the resolved colour goes to `scene` and the depth is stored.
    fn post_scene_pass(&mut self) -> Result<u64, String> {
        if self.cloud.on {
            return self.cloud.render_pass(self.device, self.depth_format, self.samples, true);
        }
        let msaa = self.samples > 1;
        let color = VkAttachmentDescription {
            flags: 0,
            format: FORMAT_R16G16B16A16_SFLOAT,
            samples: self.samples,
            load_op: ATTACHMENT_LOAD_OP_CLEAR,
            store_op: if msaa { ATTACHMENT_STORE_OP_DONT_CARE } else { ATTACHMENT_STORE_OP_STORE },
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
            final_layout: IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
        };
        let depth = VkAttachmentDescription {
            flags: 0,
            format: self.depth_format,
            samples: self.samples,
            load_op: ATTACHMENT_LOAD_OP_CLEAR,
            store_op: ATTACHMENT_STORE_OP_STORE,
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
            final_layout: IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        };
        let mut resolve = color;
        resolve.samples = 1;
        resolve.load_op = ATTACHMENT_LOAD_OP_DONT_CARE;
        resolve.store_op = ATTACHMENT_STORE_OP_STORE;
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
            VkSubpassDependency { src_subpass: SUBPASS_EXTERNAL, dst_subpass: 0, src_stage_mask: PIPELINE_STAGE_TRANSFER_BIT, dst_stage_mask: attach_stages, src_access_mask: ACCESS_TRANSFER_READ_BIT, dst_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT | ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT, dependency_flags: 0 },
            VkSubpassDependency { src_subpass: 0, dst_subpass: SUBPASS_EXTERNAL, src_stage_mask: PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, dst_stage_mask: PIPELINE_STAGE_TRANSFER_BIT, src_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT, dst_access_mask: ACCESS_TRANSFER_READ_BIT, dependency_flags: 0 },
        ];
        let info = VkRenderPassCreateInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
            p_next: null(),
            flags: 0,
            attachment_count: if msaa { 3 } else { 2 },
            p_attachments: attachments.as_ptr(),
            subpass_count: 1,
            p_subpasses: &subpass,
            dependency_count: 2,
            p_dependencies: deps.as_ptr(),
        };
        let mut pass: u64 = 0;
        // SAFETY: valid device; the info and everything it points to live until the call returns
        let r = unsafe { vkCreateRenderPass(self.device, &info, null(), &mut pass) };
        vk("vkCreateRenderPass", r)?;
        Ok(pass)
    }

    // A pass of one full-screen draw into one colour image, whose old content is not needed; it ends ready to be read (`end` layout).
    fn post_color_pass(&mut self, format: u32, end: u32) -> Result<u64, String> {
        let color = VkAttachmentDescription {
            flags: 0,
            format: format,
            samples: 1,
            load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            store_op: ATTACHMENT_STORE_OP_STORE,
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
            final_layout: end,
        };
        let color_ref = VkAttachmentReference { attachment: 0, layout: IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL };
        let subpass = VkSubpassDescription {
            flags: 0,
            pipeline_bind_point: PIPELINE_BIND_POINT_GRAPHICS,
            input_attachment_count: 0,
            p_input_attachments: null(),
            color_attachment_count: 1,
            p_color_attachments: &color_ref,
            p_resolve_attachments: null(),
            p_depth_stencil_attachment: null(),
            preserve_attachment_count: 0,
            p_preserve_attachments: null(),
        };
        let copied = end == IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;
        let after = if copied { PIPELINE_STAGE_TRANSFER_BIT } else { PIPELINE_STAGE_FRAGMENT_SHADER_BIT };
        let reads = if copied { ACCESS_TRANSFER_READ_BIT } else { ACCESS_SHADER_READ_BIT };
        let deps: [VkSubpassDependency; 2] = [
            // whatever read the image before (a draw of this chain, or last frame's copy) is done before it is written
            VkSubpassDependency { src_subpass: SUBPASS_EXTERNAL, dst_subpass: 0, src_stage_mask: after | PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, dst_stage_mask: PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, src_access_mask: 0, dst_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT, dependency_flags: 0 },
            VkSubpassDependency { src_subpass: 0, dst_subpass: SUBPASS_EXTERNAL, src_stage_mask: PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, dst_stage_mask: after, src_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT, dst_access_mask: reads, dependency_flags: 0 },
        ];
        let info = VkRenderPassCreateInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
            p_next: null(),
            flags: 0,
            attachment_count: 1,
            p_attachments: &color,
            subpass_count: 1,
            p_subpasses: &subpass,
            dependency_count: 2,
            p_dependencies: deps.as_ptr(),
        };
        let mut pass: u64 = 0;
        // SAFETY: valid device; the info and everything it points to live until the call returns
        let r = unsafe { vkCreateRenderPass(self.device, &info, null(), &mut pass) };
        vk("vkCreateRenderPass", r)?;
        Ok(pass)
    }

    // The descriptor sets (every one of the same layout: four images) and the pipeline layout.
    fn post_sets(&mut self) -> Result<(), String> {
        let one = VkDescriptorSetLayoutBinding { binding: 0, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() };
        let mut bindings: [VkDescriptorSetLayoutBinding; BINDINGS] = [one; BINDINGS];
        for i in 0..BINDINGS {
            bindings[i].binding = i as u32;
        }
        let sl = VkDescriptorSetLayoutCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, p_next: null(), flags: 0, binding_count: BINDINGS as u32, p_bindings: bindings.as_ptr() };
        let mut set_layout: u64 = 0;
        // SAFETY: valid device; `bindings` outlives the call
        let r = unsafe { vkCreateDescriptorSetLayout(self.device, &sl, null(), &mut set_layout) };
        vk("vkCreateDescriptorSetLayout", r)?;
        self.post.set_layout = set_layout;
        let range = VkPushConstantRange { stage_flags: SHADER_STAGE_FRAGMENT_BIT, offset: 0, size: POST_PUSH_BYTES };
        let layouts: [u64; SETS] = [set_layout; SETS];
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
        self.post.layout = layout;
        let size = VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: (SETS * BINDINGS) as u32 };
        let pi = VkDescriptorPoolCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, p_next: null(), flags: 0, max_sets: SETS as u32, pool_size_count: 1, p_pool_sizes: &size };
        let mut pool: u64 = 0;
        // SAFETY: valid device; `pi` and `size` outlive the call
        let r = unsafe { vkCreateDescriptorPool(self.device, &pi, null(), &mut pool) };
        vk("vkCreateDescriptorPool", r)?;
        self.post.pool = pool;
        let ai = VkDescriptorSetAllocateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, p_next: null(), descriptor_pool: pool, descriptor_set_count: SETS as u32, p_set_layouts: layouts.as_ptr() };
        let mut sets = [0u64; SETS];
        // SAFETY: valid device; the pool has room for them all, `layouts` outlives the call, `sets` holds that many
        let r = unsafe { vkAllocateDescriptorSets(self.device, &ai, sets.as_mut_ptr()) };
        vk("vkAllocateDescriptorSets", r)?;
        self.post.sets = sets;
        Ok(())
    }

    fn post_pipelines(&mut self) -> Result<(), String> {
        self.post.modules[M_VERT] = self.shader_module(&spv::SKY_VERT)?; // the screen-covering triangle
        self.post.modules[P_DIST + 1] = if self.samples > 1 { self.shader_module(&spv::POST_DEPTH_MS_FRAG)? } else { self.shader_module(&spv::POST_DEPTH_FRAG)? };
        self.post.modules[P_AO + 1] = self.shader_module(&spv::POST_AO_FRAG)?;
        self.post.modules[P_BLUR + 1] = self.shader_module(&spv::POST_BLUR_FRAG)?;
        self.post.modules[P_BRIGHT + 1] = self.shader_module(&spv::POST_BRIGHT_FRAG)?;
        self.post.modules[P_BLOOM + 1] = self.shader_module(&spv::POST_BLOOM_FRAG)?;
        self.post.modules[P_COMPOSE + 1] = self.shader_module(&spv::POST_COMPOSE_FRAG)?;
        self.post.modules[P_GI + 1] = self.shader_module(&spv::POST_GI_FRAG)?;
        self.post.modules[P_GI_BLUR + 1] = self.shader_module(&spv::POST_GI_BLUR_FRAG)?;
        self.post.modules[P_EASU + 1] = self.shader_module(&spv::POST_EASU_FRAG)?;
        self.post.modules[P_RCAS + 1] = self.shader_module(&spv::POST_RCAS_FRAG)?;
        self.post.modules[M_TEXT_VERT] = self.shader_module(&spv::TEXT_VERT)?;
        self.post.modules[M_TEXT_FRAG] = self.shader_module(&spv::TEXT_FRAG)?;
        let m = self.post.modules;
        let v = shader_stage(SHADER_STAGE_VERTEX_BIT, m[M_VERT]);
        let f = SHADER_STAGE_FRAGMENT_BIT;
        let mut stages: [[VkPipelineShaderStageCreateInfo; 2]; PIPES] = [[v, v]; PIPES];
        for k in 0..P_SMALL {
            stages[k][1] = shader_stage(f, m[k + 1]);
        }
        stages[P_SMALL][1] = stages[P_COMPOSE][1];
        stages[P_TEXT] = [shader_stage(SHADER_STAGE_VERTEX_BIT, m[M_TEXT_VERT]), shader_stage(f, m[M_TEXT_FRAG])];

        let none = VkPipelineVertexInputStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            vertex_binding_description_count: 0,
            p_vertex_binding_descriptions: null(),
            vertex_attribute_description_count: 0,
            p_vertex_attribute_descriptions: null(),
        };
        let binding = VkVertexInputBindingDescription { binding: 0, stride: TEXT_VERTEX_BYTES as u32, input_rate: VERTEX_INPUT_RATE_VERTEX };
        let attrs: [VkVertexInputAttributeDescription; 2] = [
            VkVertexInputAttributeDescription { location: 0, binding: 0, format: FORMAT_R32G32_SFLOAT, offset: 0 },
            VkVertexInputAttributeDescription { location: 1, binding: 0, format: FORMAT_R8G8B8A8_UNORM, offset: 8 },
        ];
        let text_in = VkPipelineVertexInputStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            vertex_binding_description_count: 1,
            p_vertex_binding_descriptions: &binding,
            vertex_attribute_description_count: 2,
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
            cull_mode: CULL_MODE_NONE,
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
            rasterization_samples: 1,
            sample_shading_enable: FALSE,
            min_sample_shading: 0.0,
            p_sample_mask: null(),
            alpha_to_coverage_enable: FALSE,
            alpha_to_one_enable: FALSE,
        };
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
        // the overlay goes over the picture by its cover (premultiplied); the picture's alpha stays 1
        let mut over = att;
        over.blend_enable = TRUE;
        over.dst_color_blend_factor = BLEND_FACTOR_ONE_MINUS_SRC_ALPHA;
        over.src_alpha_blend_factor = BLEND_FACTOR_ZERO;
        over.dst_alpha_blend_factor = BLEND_FACTOR_ONE;
        let blend = VkPipelineColorBlendStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, p_next: null(), flags: 0, logic_op_enable: FALSE, logic_op: LOGIC_OP_COPY, attachment_count: 1, p_attachments: &att, blend_constants: [0.0; 4] };
        let mut blend_over = blend;
        blend_over.p_attachments = &over;

        let base = VkGraphicsPipelineCreateInfo {
            s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            stage_count: 2,
            p_stages: stages[0].as_ptr(),
            p_vertex_input_state: &none,
            p_input_assembly_state: &assembly,
            p_tessellation_state: null(),
            p_viewport_state: &vstate,
            p_rasterization_state: &raster,
            p_multisample_state: &samples,
            p_depth_stencil_state: null(),
            p_color_blend_state: &blend,
            p_dynamic_state: &dynamic as *const VkPipelineDynamicStateCreateInfo as *const u8,
            layout: self.post.layout,
            render_pass: self.post.pass_rgba,
            subpass: 0,
            base_pipeline_handle: 0,
            base_pipeline_index: -1,
        };
        let mut infos: [VkGraphicsPipelineCreateInfo; PIPES] = [base; PIPES];
        for k in 0..PIPES {
            infos[k].p_stages = stages[k].as_ptr();
        }
        infos[P_DIST].render_pass = self.post.pass_dist;
        infos[P_AO].render_pass = self.post.pass_ao;
        infos[P_BLUR].render_pass = self.post.pass_ao;
        infos[P_BRIGHT].render_pass = self.post.pass_hdr;
        infos[P_BLOOM].render_pass = self.post.pass_hdr;
        infos[P_GI].render_pass = self.post.pass_hdr;
        infos[P_GI_BLUR].render_pass = self.post.pass_hdr;
        infos[P_COMPOSE].render_pass = self.post.pass_final;
        infos[P_RCAS].render_pass = self.post.pass_final;
        infos[P_TEXT].render_pass = self.post.pass_final;
        infos[P_TEXT].p_vertex_input_state = &text_in;
        infos[P_TEXT].p_color_blend_state = &blend_over;
        let mut pipes: [u64; PIPES] = [0u64; PIPES];
        // SAFETY: the infos and all they point to (locals above) live until the call returns; `pipes` has room for all of them
        let r = unsafe { vkCreateGraphicsPipelines(self.device, self.pipeline_cache, PIPES as u32, infos.as_ptr(), null(), pipes.as_mut_ptr()) };
        // a failed call may still have made some of them, so keep whatever handles there are
        self.post.pipes = pipes;
        vk("vkCreateGraphicsPipelines", r)
    }

    // The images, framebuffers and descriptor sets of the current frame size (after the frame's own images).
    pub(super) fn create_post_targets(&mut self) -> Result<(), String> {
        let (w, h) = (self.scene_w, self.scene_h);
        let half = ((w + 1) / 2, (h + 1) / 2);
        let quarter = ((w / 4).max(1), (h / 4).max(1));
        let (small, raised) = if self.scaled() { ((w, h), (self.width, self.height)) } else { ((1, 1), (1, 1)) };
        self.post.size = [(w, h), (w, h), half, half, quarter, quarter, quarter, quarter, small, raised];
        if self.samples > 1 {
            let (mi, mm, mv) = self.create_image_sized(FORMAT_R16G16B16A16_SFLOAT, self.samples, IMAGE_USAGE_COLOR_ATTACHMENT_BIT, IMAGE_ASPECT_COLOR_BIT, w, h)?;
            self.post.msaa_image = mi;
            self.post.msaa_mem = mm;
            self.post.msaa_view = mv;
        }
        for i in 0..IMAGES {
            let format = if i == DIST {
                FORMAT_R32_SFLOAT
            } else if i == AO_A || i == AO_B {
                self.post.ao_format
            } else if i == SMALL || i == RAISED {
                FORMAT_R8G8B8A8_UNORM
            } else {
                FORMAT_R16G16B16A16_SFLOAT
            };
            let (iw, ih) = self.post.size[i];
            let (image, mem, view) = self.create_image_sized(format, 1, IMAGE_USAGE_COLOR_ATTACHMENT_BIT | IMAGE_USAGE_SAMPLED_BIT, IMAGE_ASPECT_COLOR_BIT, iw, ih)?;
            self.post.image[i] = image;
            self.post.mem[i] = mem;
            self.post.view[i] = view;
        }
        for i in 0..IMAGES {
            if i != SCENE {
                let pass = if i == DIST {
                    self.post.pass_dist
                } else if i == AO_A || i == AO_B {
                    self.post.pass_ao
                } else if i == SMALL || i == RAISED {
                    self.post.pass_rgba
                } else {
                    self.post.pass_hdr
                };
                let (iw, ih) = self.post.size[i];
                let views: [u64; 1] = [self.post.view[i]];
                self.post.target[i] = self.post_framebuffer(pass, &views, iw, ih)?;
            }
        }
        let msaa = self.samples > 1;
        let scene: [u64; 3] = if msaa { [self.post.msaa_view, self.depth_view, self.post.view[SCENE]] } else { [self.post.view[SCENE], self.depth_view, 0] };
        let pass = self.post.scene_pass;
        let count = if msaa { 3 } else { 2 };
        self.post.scene_fb = self.post_framebuffer(pass, &scene[0..count], w, h)?;
        let views: [u64; 1] = [self.color_view];
        let pass = self.post.pass_final;
        self.post.final_fb = self.post_framebuffer(pass, &views, self.width, self.height)?;

        let read = IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL;
        let (near, linear) = (self.post.nearest, self.post.linear);
        if self.post.depth_usage != 0 {
            // a view of the depth alone, also when the format has a stencil
            let vinfo = VkImageViewCreateInfo {
                s_type: STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
                p_next: null(),
                flags: 0,
                image: self.depth_image,
                view_type: IMAGE_VIEW_TYPE_2D,
                format: self.depth_format,
                components: VkComponentMapping { r: COMPONENT_SWIZZLE_IDENTITY, g: COMPONENT_SWIZZLE_IDENTITY, b: COMPONENT_SWIZZLE_IDENTITY, a: COMPONENT_SWIZZLE_IDENTITY },
                subresource_range: VkImageSubresourceRange { aspect_mask: IMAGE_ASPECT_DEPTH_BIT, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 },
            };
            let mut view: u64 = 0;
            // SAFETY: valid device, info and image
            let r = unsafe { vkCreateImageView(self.device, &vinfo, null(), &mut view) };
            vk("vkCreateImageView", r)?;
            self.post.depth_view = view;
            self.post_bind(S_DEPTH, 0, near, view, IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL);
        }
        let v = self.post.view;
        self.post_bind(S_AO, 0, near, v[DIST], read);
        self.post_bind(S_BLUR_X, 0, near, v[AO_A], read);
        self.post_bind(S_BLUR_X, 2, near, v[DIST], read);
        self.post_bind(S_BLUR_Y, 0, near, v[AO_B], read);
        self.post_bind(S_BLUR_Y, 2, near, v[DIST], read);
        self.post_bind(S_BRIGHT, 0, linear, v[SCENE], read);
        self.post_bind(S_BLOOM_X, 0, linear, v[GLOW_A], read);
        self.post_bind(S_BLOOM_Y, 0, linear, v[GLOW_B], read);
        self.post_bind(S_GI, 0, linear, v[SCENE], read);
        self.post_bind(S_GI, 1, near, v[DIST], read);
        self.post_bind(S_GI, 2, near, v[AO_A], read);
        self.post_bind(S_GI_BLUR_X, 0, near, v[GI_A], read);
        self.post_bind(S_GI_BLUR_X, 2, near, v[DIST], read);
        self.post_bind(S_GI_BLUR_Y, 0, near, v[GI_B], read);
        self.post_bind(S_GI_BLUR_Y, 2, near, v[DIST], read);
        self.post_bind(S_COMPOSE, 0, near, v[SCENE], read);
        self.post_bind(S_COMPOSE, 1, near, v[AO_A], read);
        self.post_bind(S_COMPOSE, 2, near, v[DIST], read);
        self.post_bind(S_COMPOSE, 3, linear, v[GLOW_A], read);
        self.post_bind(S_COMPOSE, 4, linear, v[GI_A], read);
        self.post_bind(S_EASU, 0, near, v[SMALL], read);
        self.post_bind(S_RCAS, 0, near, v[RAISED], read);
        self.post.ao_ready = false;
        self.post.bloom_ready = false;
        Ok(())
    }

    fn post_framebuffer(&mut self, pass: u64, views: &[u64], w: i32, h: i32) -> Result<u64, String> {
        let info = VkFramebufferCreateInfo {
            s_type: STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO,
            p_next: null(),
            flags: 0,
            render_pass: pass,
            attachment_count: views.len() as u32,
            p_attachments: views.as_ptr(),
            width: w as u32,
            height: h as u32,
            layers: 1,
        };
        let mut fb: u64 = 0;
        // SAFETY: the views belong to this device and match the render pass
        let r = unsafe { vkCreateFramebuffer(self.device, &info, null(), &mut fb) };
        vk("vkCreateFramebuffer", r)?;
        Ok(fb)
    }

    fn post_bind(&mut self, set: usize, binding: u32, sampler: u64, view: u64, layout: u32) {
        let info = VkDescriptorImageInfo { sampler: sampler, image_view: view, image_layout: layout };
        let write = VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: null(), dst_set: self.post.sets[set], dst_binding: binding, dst_array_element: 0, descriptor_count: 1, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, p_image_info: &info, p_buffer_info: null(), p_texel_buffer_view: null() };
        // SAFETY: valid device; the sets are not in use (nothing is recording or on the queue when the targets are made)
        unsafe { vkUpdateDescriptorSets(self.device, 1, &write, 0, null()) };
    }

    // Releases what create_post_targets made (the device is idle). Handles that were never made are 0, which every call ignores.
    pub(super) fn destroy_post_targets(&mut self) {
        let d = self.device;
        // SAFETY (each call below): the handle is either 0 (a no-op) or was created from this device, which is idle
        unsafe {
            vkDestroyFramebuffer(d, self.post.scene_fb, null());
            vkDestroyFramebuffer(d, self.post.final_fb, null());
            vkDestroyImageView(d, self.post.depth_view, null());
            vkDestroyImageView(d, self.post.msaa_view, null());
            vkDestroyImage(d, self.post.msaa_image, null());
            for i in 0..IMAGES {
                vkDestroyFramebuffer(d, self.post.target[i], null());
                vkDestroyImageView(d, self.post.view[i], null());
                vkDestroyImage(d, self.post.image[i], null());
            }
        }
        let mm = self.post.msaa_mem;
        self.free_memory(mm);
        for i in 0..IMAGES {
            let m = self.post.mem[i];
            self.free_memory(m);
        }
        self.post.scene_fb = 0;
        self.post.final_fb = 0;
        self.post.depth_view = 0;
        self.post.msaa_view = 0;
        self.post.msaa_image = 0;
        self.post.msaa_mem = 0;
        self.post.target = [0u64; IMAGES];
        self.post.view = [0u64; IMAGES];
        self.post.image = [0u64; IMAGES];
        self.post.mem = [0u64; IMAGES];
    }

    // Releases everything of the post passes (the device is idle; the glyph image goes with the other textures).
    pub(super) fn destroy_post(&mut self) {
        self.destroy_post_targets();
        let d = self.device;
        // SAFETY (each call below): the handle is either 0 (a no-op) or was created from this device, which is idle
        unsafe {
            for i in 0..PIPES {
                vkDestroyPipeline(d, self.post.pipes[i], null());
            }
            for i in 0..MODS {
                vkDestroyShaderModule(d, self.post.modules[i], null());
            }
            vkDestroyPipelineLayout(d, self.post.layout, null());
            vkDestroyDescriptorPool(d, self.post.pool, null());
            vkDestroyDescriptorSetLayout(d, self.post.set_layout, null());
            vkDestroySampler(d, self.post.nearest, null());
            vkDestroySampler(d, self.post.linear, null());
            vkDestroyRenderPass(d, self.post.scene_pass, null());
            vkDestroyRenderPass(d, self.post.pass_dist, null());
            vkDestroyRenderPass(d, self.post.pass_ao, null());
            vkDestroyRenderPass(d, self.post.pass_rgba, null());
            vkDestroyRenderPass(d, self.post.pass_hdr, null());
            vkDestroyRenderPass(d, self.post.pass_final, null());
        }
        self.post = Post::off();
    }

    // At the start of a frame: notes the camera and says which pass and framebuffer the scene is drawn in.
    pub(super) fn post_begin(&mut self, camera: &Camera, sun: Vec3, tan_x: f32, tan_y: f32) -> (u64, u64) {
        if !self.post.on {
            return (self.render_pass, self.framebuffer);
        }
        self.post.cam = [camera.near, camera.far, tan_x, tan_y];
        let (exposure, night, shadow_str) = self.look_tone();
        self.post.tone = [exposure, night, shadow_str, 0.32];
        let right = camera.right();
        let up = camera.up();
        let fwd = camera.forward();
        self.post.sun_view = [sun.dot(right), sun.dot(up), sun.dot(fwd), if shadow_str > 0.05 { 1.0 } else { 0.0 }];
        self.post.verts.clear();
        self.post.room = TEXT_MAX_VERTICES;
        // Last frame's post passes read the images the scene is about to be drawn into. The pass's own dependency (kept as the usual
        // pass has it) starts at the transfer stage, so chain the reads to that.
        let to = PIPELINE_STAGE_TRANSFER_BIT | PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT | PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT | PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT;
        // SAFETY: recording, outside a render pass; an execution dependency only
        unsafe { vkCmdPipelineBarrier(self.cmd, PIPELINE_STAGE_FRAGMENT_SHADER_BIT, to, 0, 0, std::ptr::null(), 0, std::ptr::null(), 0, std::ptr::null()) };
        (self.post.scene_pass, self.post.scene_fb)
    }

    // One pass of a full-screen draw: begins it, draws if `pipe` is below PIPES, and leaves it open.
    fn post_open(&mut self, pass: u64, fb: u64, w: i32, h: i32, pipe: usize, set: usize, v: [f32; 4]) {
        let rp = VkRenderPassBeginInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
            p_next: null(),
            render_pass: pass,
            framebuffer: fb,
            render_area: VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: w as u32, height: h as u32 } },
            clear_value_count: 0,
            p_clear_values: null(),
        };
        // SAFETY: recording outside a render pass; nothing in these passes is cleared
        unsafe { vkCmdBeginRenderPass(self.cmd, &rp, SUBPASS_CONTENTS_INLINE) };
        if pipe >= PIPES {
            return;
        }
        let viewport = VkViewport { x: 0.0, y: 0.0, width: w as f32, height: h as f32, min_depth: 0.0, max_depth: 1.0 };
        let scissor = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: w as u32, height: h as u32 } };
        let c = self.post.cam;
        let tn = self.post.tone;
        let sv = self.post.sun_view;
        let pc: [f32; 20] = [
            c[0], c[1], c[2], c[3],
            self.scene_w as f32, self.scene_h as f32, self.samples as f32, self.post.lens[1],
            v[0], v[1], v[2], v[3],
            tn[0], tn[1], tn[2], tn[3],
            sv[0], sv[1], sv[2], sv[3],
        ];
        let sets: [u64; 1] = [self.post.sets[set]];
        // SAFETY: recording inside the pass the pipeline was made for; the set holds every image its shader reads, in the layouts it
        // names; pc is POST_PUSH_BYTES long
        unsafe {
            vkCmdSetViewport(self.cmd, 0, 1, &viewport);
            vkCmdSetScissor(self.cmd, 0, 1, &scissor);
            vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.post.pipes[pipe]);
            vkCmdBindDescriptorSets(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.post.layout, 0, 1, sets.as_ptr(), 0, std::ptr::null());
            vkCmdPushConstants(self.cmd, self.post.layout, SHADER_STAGE_FRAGMENT_BIT, 0, POST_PUSH_BYTES, pc.as_ptr() as *const u8);
            vkCmdDraw(self.cmd, 3, 1, 0, 0);
        }
    }

    // A whole pass into image `target` of the chain. With `draw` false it only brings the image into the layout its readers name.
    fn post_step(&mut self, target: usize, draw: bool, pipe: usize, set: usize, v: [f32; 4]) {
        let pass = if target == DIST {
            self.post.pass_dist
        } else if target == AO_A || target == AO_B {
            self.post.pass_ao
        } else if target == SMALL || target == RAISED {
            self.post.pass_rgba
        } else {
            self.post.pass_hdr
        };
        let fb = self.post.target[target];
        let (w, h) = self.post.size[target];
        self.post_open(pass, fb, w, h, if draw { pipe } else { PIPES }, set, v);
        // SAFETY: recording, inside the pass just begun
        unsafe { vkCmdEndRenderPass(self.cmd) };
    }

    // Ends the scene and whatever comes after it, up to the finished picture in the colour image (TRANSFER_SRC_OPTIMAL).
    pub(super) fn finish_picture(&mut self) {
        self.water_flush(); // (cloud_pass has done it in any frame with something see-through)
        self.marks.mark(self.cmd, marks::SCENE); // if nothing see-through was drawn
        if !self.post.on {
            self.record_overlay();
            // SAFETY: recording, inside the render pass
            unsafe { vkCmdEndRenderPass(self.cmd) };
            self.marks.mark(self.cmd, marks::POST);
            return;
        }
        self.cloud_pass(); // if nothing see-through was drawn
        // SAFETY: recording, inside the scene's pass
        unsafe { vkCmdEndRenderPass(self.cmd) };
        self.marks.mark(self.cmd, marks::CLOUDS);
        self.post_barriers();
        let ao = self.post.ao;
        if ao || !self.post.ao_ready {
            self.post_step(DIST, ao, P_DIST, S_DEPTH, [0.0; 4]);
            self.post_step(AO_A, ao, P_AO, S_AO, [0.0; 4]);
            self.post_step(AO_B, ao, P_BLUR, S_BLUR_X, [1.0, 0.0, 0.0, 0.0]);
            self.post_step(AO_A, ao, P_BLUR, S_BLUR_Y, [0.0, 1.0, 0.0, 0.0]);
            self.post_step(GI_A, ao, P_GI, S_GI, [0.0; 4]);
            self.post_step(GI_B, ao, P_GI_BLUR, S_GI_BLUR_X, [1.0, 0.0, 0.0, 0.0]);
            self.post_step(GI_A, ao, P_GI_BLUR, S_GI_BLUR_Y, [0.0, 1.0, 0.0, 0.0]);
            self.post.ao_ready = true;
        }
        let bloom = self.post.bloom;
        if bloom || !self.post.bloom_ready {
            let (qw, qh) = self.post.size[GLOW_A];
            let (tx, ty) = (1.0 / (qw as f32), 1.0 / (qh as f32));
            let spread = ((self.scene_h as f32) / 720.0).max(1.0);
            self.post_step(GLOW_A, bloom, P_BRIGHT, S_BRIGHT, [0.0, 0.0, tx, ty]);
            for k in 0..2 {
                let step = if k == 0 { spread } else { spread * 2.2 };
                self.post_step(GLOW_B, bloom, P_BLOOM, S_BLOOM_X, [tx * step, 0.0, tx, ty]);
                self.post_step(GLOW_A, bloom, P_BLOOM, S_BLOOM_Y, [0.0, ty * step, tx, ty]);
            }
            self.post.bloom_ready = true;
        }
        let ssgi = if ao { self.post.tone[3] } else { 0.0 };
        let flags = [if ao { 1.0 + self.post.lens[0] } else { 0.0 }, if bloom { 1.0 } else { 0.0 }, if self.post.grade { 1.0 } else { 0.0 }, ssgi];
        let (pass, fb, w, h) = (self.post.pass_final, self.post.final_fb, self.width, self.height);
        if self.scaled() {
            let size = [w as f32, h as f32, SHARP, 0.0];
            self.post_step(SMALL, true, P_SMALL, S_COMPOSE, flags);
            self.post_step(RAISED, true, P_EASU, S_EASU, size);
            self.post_open(pass, fb, w, h, P_RCAS, S_RCAS, size);
        } else {
            self.post_open(pass, fb, w, h, P_COMPOSE, S_COMPOSE, flags);
        }
        self.post_overlay();
        // SAFETY: recording, inside the final pass
        unsafe { vkCmdEndRenderPass(self.cmd) };
        self.marks.mark(self.cmd, marks::POST);
    }

    // Depth of field: how wide a point infinitely far behind what is sharp gets, of the picture's width (0: all is sharp), and how far in front of
    // the eye it is sharp (renderer units). The richer look only, and with its ambient occlusion on: that is what reads the distances.
    pub fn set_lens(&mut self, blur: f32, focus: f32) {
        self.post.lens = [blur.max(0.0), focus.max(0.0)];
    }

    pub fn post_options(&self) -> (bool, bool, bool) {
        (self.post.ao, self.post.bloom, self.post.grade)
    }

    pub fn set_post_options(&mut self, ao: bool, bloom: bool, grade: bool) {
        self.post.ao = self.post.depth_usage != 0 && ao;
        self.post.bloom = bloom;
        self.post.grade = grade;
    }

    // What the scene's colour and depth, from being drawn into to being read.
    fn post_barriers(&mut self) {
        let range = VkImageSubresourceRange { aspect_mask: IMAGE_ASPECT_COLOR_BIT, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
        let color = VkImageMemoryBarrier {
            s_type: STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            p_next: null(),
            src_access_mask: ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
            dst_access_mask: ACCESS_SHADER_READ_BIT,
            old_layout: IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
            new_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
            src_queue_family_index: QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: QUEUE_FAMILY_IGNORED,
            image: self.post.image[SCENE],
            subresource_range: range,
        };
        let aspect = if self.depth_format == FORMAT_D32_SFLOAT { IMAGE_ASPECT_DEPTH_BIT } else { IMAGE_ASPECT_DEPTH_BIT | IMAGE_ASPECT_STENCIL_BIT };
        let mut depth = color;
        depth.src_access_mask = ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT;
        depth.old_layout = if self.cloud.on { IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL } else { IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
        depth.new_layout = IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL;
        depth.image = self.depth_image;
        depth.subresource_range.aspect_mask = aspect;
        let barriers: [VkImageMemoryBarrier; 2] = [color, depth];
        let count: u32 = if self.post.depth_usage != 0 { 2 } else { 1 };
        // the transfer stage is what the scene pass's own dependency ends at
        let from = PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT | PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT | PIPELINE_STAGE_TRANSFER_BIT;
        // SAFETY: recording outside a render pass; both images are this frame's and in the layouts named as old
        unsafe { vkCmdPipelineBarrier(self.cmd, from, PIPELINE_STAGE_FRAGMENT_SHADER_BIT, 0, 0, std::ptr::null(), 0, std::ptr::null(), count, barriers.as_ptr()) };
    }

    // ---- the overlay -----------------------------------------------------------------------------------------------

    // The overlay's vertices go through the dynamic buffer, as the plain one's do.
    fn post_overlay(&mut self) {
        if self.post.verts.is_empty() {
            return;
        }
        let bytes = self.post.verts.len() * TEXT_VERTEX_BYTES;
        if self.dyn_cursor + bytes > DYNAMIC_BYTES {
            self.dynamic_overflow = true;
            self.post.verts.clear();
            return;
        }
        // SAFETY: dyn_ptr maps DYNAMIC_BYTES bytes and the range [cursor, cursor + bytes) is inside them
        unsafe { std::ptr::copy_nonoverlapping(self.post.verts.as_ptr() as *const u8, self.dyn_ptr.add(self.dyn_cursor), bytes) };
        let offs: [u64; 1] = [self.dyn_cursor as u64];
        let bufs: [u64; 1] = [self.dyn_buf];
        // SAFETY: recording inside the final pass, after the compose draw (viewport and scissor still hold the whole frame); the overlay
        // pipeline belongs to the pass; the vertices were just written
        unsafe {
            vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.post.pipes[P_TEXT]);
            vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, self.post.verts.len() as u32, 1, 0, 0);
        }
        self.dyn_cursor += (bytes + 15) & !15usize;
        self.post.verts.clear();
    }

    // Two triangles over the pixels x0..x1, y0..y1.
    fn post_quad(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, color: [u8; 4]) {
        if self.post.verts.len() + 6 > self.post.room {
            return;
        }
        let sx = 2.0 / (self.width as f32);
        let sy = 2.0 / (self.height as f32);
        let (l, t, r, b) = (x0 * sx - 1.0, y0 * sy - 1.0, x1 * sx - 1.0, y1 * sy - 1.0);
        let a = TextVertex { pos: [l, t], color: color };
        let c = TextVertex { pos: [r, t], color: color };
        let d = TextVertex { pos: [r, b], color: color };
        let e = TextVertex { pos: [l, b], color: color };
        self.post.verts.push(a);
        self.post.verts.push(c);
        self.post.verts.push(d);
        self.post.verts.push(a);
        self.post.verts.push(d);
        self.post.verts.push(e);
    }

    // A triangle of the overlay with a colour and a cover (the fourth byte) at each corner, at places given in pixels of the frame but not
    // bound to whole ones: a shape whose cover falls to nothing over its last pixel has a smooth edge. Only with the look on.
    pub fn hud_triangle(&mut self, at: [[f32; 2]; 3], color: [[u8; 4]; 3]) {
        if !self.post.on && self.plain_triangles {
            // (the plain overlay does not mix colours: a triangle that fades out is an outline's, and is left out)
            if color.iter().all(|c| c[3] == 255) {
                self.plain_triangle(at, color);
            }
            return;
        }
        if !self.post.on || self.post.verts.len() + 3 > self.post.room {
            return;
        }
        let sx = 2.0 / (self.width as f32);
        let sy = 2.0 / (self.height as f32);
        for i in 0..3 {
            self.post.verts.push(TextVertex { pos: [at[i][0] * sx - 1.0, at[i][1] * sy - 1.0], color: color[i] });
        }
    }

    // How many more vertices this frame's overlay takes with the look on (a rectangle is six): beyond that nothing more is drawn, silently.
    pub fn hud_room(&self) -> usize {
        self.post.room - self.post.verts.len().min(self.post.room)
    }

    // From here to the end of the frame the overlay draws what has to be seen over everything else (a console, a menu): it has room of its
    // own, so that a full overlay (a map with all its names) does not cut it short.
    pub fn hud_top(&mut self) {
        self.post.room = self.post.verts.len().max(TEXT_MAX_VERTICES) + TOP_VERTICES;
    }

    // hud_rect with the look on.
    pub(super) fn post_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        if w > 0 && h > 0 {
            self.post_quad(x as f32, y as f32, (x + w) as f32, (y + h) as f32, [c.r, c.g, c.b, 255]);
        }
    }

    pub(super) fn post_panel(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color, alpha: f32) {
        if w > 0 && h > 0 {
            let a = (alpha.max(0.0).min(1.0) * 255.0 + 0.5) as u8;
            self.post_quad(x as f32, y as f32, (x + w) as f32, (y + h) as f32, [c.r, c.g, c.b, a]);
        }
    }

    // The width of hud_label's text, pixels.
    pub fn hud_label_width(&self, scale: i32, text: &str) -> i32 {
        font::text_width(text, scale)
    }

    // The width of hud_words' text, pixels.
    pub fn hud_words_width(&self, size: i32, text: &str) -> i32 {
        words_width(size, text)
    }

    // Words in the finer font of faces.rs, large and small letters, each as wide as it needs. `size` is as hud_label's scale: the capitals stand in
    // the middle of a height of 7 * size from `y` down, and no line is wider than hud_label's would be. With the look on they have a thin
    // dark rim, but for dark ones, which stand on something light; without it they are drawn solid.
    pub fn hud_words(&mut self, x: i32, y: i32, size: i32, c: Color, alpha: f32, text: &str) {
        if alpha <= 0.0 || text.is_empty() {
            return;
        }
        let (which, k) = faces::cut(size);
        let k = k.min(LARGEST);
        let face = &faces::FACES[which];
        let top = y + (7 * size - (face.cap as i32) * k) / 2 - (face.top as i32) * k;
        let set = which * (LARGEST as usize) + (k as usize) - 1;
        if self.post.letters.is_empty() {
            self.post.letters = vec![Vec::new(); faces::FACES.len() * (LARGEST as usize)];
        }
        if self.post.letters[set].is_empty() {
            self.post.letters[set] = (0..faces::COUNT).map(|i| cut_letter(face, i, k)).collect();
        }
        let dark = (c.r as i32) + (c.g as i32) + (c.b as i32) < 300;
        let rim = if self.post.on && !dark { RIM * alpha } else { 0.0 };
        let letters = std::mem::take(&mut self.post.letters);
        let mut at = x;
        let count = text.chars().count();
        for (n, ch) in text.chars().enumerate() {
            let i = faces::index(ch);
            let wide = (face.letters[i].0 as i32) * k;
            for p in letters[set][i].iter() {
                let mut w = p.w as i32;
                if p.rim {
                    // (where letters stand one pixel apart that pixel is the next one's rim)
                    if k == 1 && n + 1 < count {
                        w = w.min(wide - (p.x as i32));
                    }
                    if rim > 0.0 && w > 0 {
                        self.post_panel(at + (p.x as i32), top + (p.y as i32), w, p.h as i32, Color::rgb(16, 16, 16), rim);
                    }
                } else {
                    self.hud_panel(at + (p.x as i32), top + (p.y as i32), w, p.h as i32, c, alpha);
                }
            }
            at += wide + k;
        }
        self.post.letters = letters;
    }

    // Text in fang's 5 x 7 font over the finished picture, with a dark rim one font pixel wide so that it reads on any ground (only with
    // the look on: see look_on; without it nothing is drawn). `x` and `y` are its top left corner and `scale` the size of a font pixel,
    // all in whole pixels, so that the letters stay sharp; `alpha` 0 to 1.
    pub fn hud_label(&mut self, x: i32, y: i32, scale: i32, c: Color, alpha: f32, text: &str) {
        if !self.post.on || alpha <= 0.0 || text.is_empty() {
            return;
        }
        // The whole line as a grid of font pixels with one to spare all round, so that nothing see-through is drawn twice.
        let bytes = text.as_bytes();
        let w = bytes.len() * 6 + 1;
        let mut ink: Vec<bool> = vec![false; w * 9];
        for i in 0..bytes.len() {
            let rows = font::glyph_rows(bytes[i]);
            for row in 0..7 {
                for col in 0..5 {
                    ink[(row + 1) * w + i * 6 + col + 1] = (rows[row] >> (4 - col)) & 1 != 0;
                }
            }
        }
        for row in 0..9 {
            let mut start = 0usize;
            let mut kind = 0; // 1 a letter's pixel, 2 the rim beside one
            for col in 0..(w + 1) {
                let mut k = 0;
                if col < w && ink[row * w + col] {
                    k = 1;
                } else if col < w {
                    for r in (row.max(1) - 1)..(row + 2).min(9) {
                        for q in (col.max(1) - 1)..(col + 2).min(w) {
                            if ink[r * w + q] {
                                k = 2;
                            }
                        }
                    }
                }
                if k != kind {
                    let color = if kind == 1 { c } else { Color::rgb(16, 16, 16) };
                    let cover = if kind == 1 { alpha } else { 0.6 * alpha };
                    if kind != 0 {
                        self.post_panel(x + ((start as i32) - 1) * scale, y + ((row as i32) - 1) * scale, ((col - start) as i32) * scale, scale, color, cover);
                    }
                    start = col;
                    kind = k;
                }
            }
        }
    }
}

// The width of hud_words' text, pixels.
pub fn words_width(size: i32, text: &str) -> i32 {
    let (which, k) = faces::cut(size);
    let k = k.min(LARGEST);
    let mut w = 0;
    for ch in text.chars() {
        w += (faces::FACES[which].letters[faces::index(ch)].0 as i32 + 1) * k;
    }
    (w - k).max(0)
}

// hud_words' rectangles from (x, y) on, for who keeps them and draws them itself: (x, y, wide, high, is it of the rim).
pub fn words_pieces<F: FnMut(i32, i32, i32, i32, bool)>(x: i32, y: i32, size: i32, text: &str, mut each: F) {
    let (which, k) = faces::cut(size);
    let k = k.min(LARGEST);
    let face = &faces::FACES[which];
    let top = y + (7 * size - (face.cap as i32) * k) / 2 - (face.top as i32) * k;
    let mut at = x;
    let count = text.chars().count();
    for (n, ch) in text.chars().enumerate() {
        let i = faces::index(ch);
        let wide = (face.letters[i].0 as i32) * k;
        for p in cut_letter(face, i, k).iter() {
            let w = if p.rim && k == 1 && n + 1 < count { (p.w as i32).min(wide - (p.x as i32)) } else { p.w as i32 };
            if w > 0 {
                each(at + (p.x as i32), top + (p.y as i32), w, p.h as i32, p.rim);
            }
        }
        at += wide + k;
    }
}
