// fangray::tracer - the scene on the card (textures, triangles, their trees for the ray cores) and the passes of a frame.
use crate::gpu::{vk, whole, Buffer, Gpu, Picture};
use crate::model::{Material, Model, Vertex, NO_TEXTURE};
use crate::spv;
use crate::sys::*;
use fang::math::{cos, sin, tan, Vec3};
use fangvk::sys::*;
use std::ptr::null;

// A rectangle that shines, or an opening through which the sky does: its middle, its half sides (it shines along u x v) and its light.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Light {
    pub at: [f32; 3],
    pub sky: f32,
    pub u: [f32; 4],
    pub v: [f32; 4],
    pub light: [f32; 4],
}

impl Light {
    pub fn new(at: Vec3, u: Vec3, v: Vec3, light: [f32; 3], sky: bool) -> Light {
        Light { at: [at.x, at.y, at.z], sky: if sky { 1.0 } else { 0.0 }, u: [u.x, u.y, u.z, 0.0], v: [v.x, v.y, v.z, 0.0], light: [light[0], light[1], light[2], 0.0] }
    }
}

#[derive(Clone, Copy)]
pub struct Place {
    pub model: usize,
    pub rows: [f32; 12], // three rows of a matrix: turned, scaled evenly, moved
}

#[derive(Default)]
pub struct Scene {
    pub models: Vec<Model>,
    pub places: Vec<Place>,
    pub lights: Vec<Light>,
    pub room: [[f32; 3]; 2],
}

#[derive(Clone, Copy)]
pub struct View {
    pub eye: Vec3,
    pub yaw: f32,   // radians; 0 looks along -z, more turns left
    pub pitch: f32, // more looks up
    pub fov: f32,   // of the picture's height, radians
    pub lens: f32,  // radius of the opening in metres, 0: all is sharp
    pub focus: f32,
}

#[derive(Clone, Copy)]
pub struct Sky {
    pub sun: Vec3, // towards it
    pub sun_light: [f32; 3],
    pub zenith: [f32; 3],
    pub horizon: [f32; 3],
    pub strength: f32,
    pub dust: f32,
}

impl View {
    fn key(&self) -> [f32; 8] {
        [self.eye.x, self.eye.y, self.eye.z, self.yaw, self.pitch, self.fov, self.lens, self.focus]
    }
}

impl Sky {
    fn key(&self) -> [f32; 14] {
        let (a, b, c) = (self.sun_light, self.zenith, self.horizon);
        [self.sun.x, self.sun.y, self.sun.z, a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2], self.strength, self.dust]
    }
}

#[derive(Clone, Copy)]
pub struct Quality {
    pub paths: u32,
    pub bounces: u32,
    pub stops: f32, // brighter or darker than the eye would have it
    pub show: u32,  // 0 the picture; 1 one frame's light, 2 the plain sum, 3 colours, 4 normals, 5 the smoothed picture
}

const PICTURES: usize = 35;
const SLOTS: u32 = 40;
const TEXTURES: usize = 1024;
const HDR: usize = 22;
const BLOOM: usize = 26;
const LEVELS: usize = 6;
const EYE: usize = 32;
const OUT: usize = 33;
const FRAME_BYTES: u64 = 256;
const PASSES: usize = 6; // trace, steady, smooth, join, glow, show
const MARKS: u32 = 7;
const LABEL_BYTES: usize = 4 << 20;

struct Tree {
    handle: u64,
    buffer: Buffer,
    address: u64,
}

struct Chain {
    handle: u64,
    images: Vec<u64>,
    done: Vec<u64>, // a semaphore for each image
    width: u32,
    height: u32,
}

pub struct Tracer {
    pub gpu: Gpu,
    pub width: u32,
    pub height: u32,
    pub still: u32, // frames added up since something changed
    pub triangles: u64,
    pub micros: [f32; 6], // the last frame's passes
    frame: u32,
    set_layout: u64,
    layout: u64,
    pipes: [u64; PASSES],
    set: u64,
    cmd: VkCommandBuffer,
    fence: u64,
    got: u64, // the semaphore of an acquired image
    pending: bool,
    marks: u64,
    uniform: Buffer,
    pictures: Vec<Picture>,
    textures: Vec<Picture>,
    keep: Vec<Buffer>,
    trees: Vec<Tree>,
    lights: u32,
    room: [[f32; 3]; 2],
    chain: Option<Chain>,
    pub vsync: bool,
    last: Option<(View, Sky)>,
    label: (u32, u32, Vec<u8>), // laid over the picture's corner; 0 wide: none
    label_at: Buffer,
}

fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: plain #[repr(C)] numbers without gaps, read as bytes
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Geo {
    verts: u32,
    first: u32,
    mat: u32,
    flags: u32,
}

impl Tracer {
    // window: the handles fangvk::window::Window gives, or none (pictures only).
    pub fn new(window: Option<(usize, usize)>, scene: &Scene, width: u32, height: u32) -> Result<Tracer, String> {
        let mut gpu = Gpu::new(window)?;
        let d = gpu.device;
        // ---- the one descriptor set ----
        let bind = |binding: u32, kind: u32, count: u32| VkDescriptorSetLayoutBinding { binding, descriptor_type: kind, descriptor_count: count, stage_flags: SHADER_STAGE_COMPUTE_BIT, p_immutable_samplers: null() };
        let binds = [
            bind(0, DESCRIPTOR_TYPE_ACCELERATION_STRUCTURE_KHR, 1),
            bind(1, DESCRIPTOR_TYPE_STORAGE_BUFFER, 1),
            bind(2, DESCRIPTOR_TYPE_STORAGE_BUFFER, 1),
            bind(3, DESCRIPTOR_TYPE_STORAGE_BUFFER, 1),
            bind(4, DESCRIPTOR_TYPE_STORAGE_BUFFER, 1),
            bind(5, DESCRIPTOR_TYPE_STORAGE_BUFFER, 1),
            bind(6, DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, TEXTURES as u32),
            bind(7, DESCRIPTOR_TYPE_UNIFORM_BUFFER, 1),
            bind(8, DESCRIPTOR_TYPE_STORAGE_IMAGE, SLOTS),
            bind(9, DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, SLOTS),
        ];
        let li = VkDescriptorSetLayoutCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, p_next: null(), flags: 0, binding_count: binds.len() as u32, p_bindings: binds.as_ptr() };
        let mut set_layout = 0u64;
        // SAFETY: the structures live for the call (so for every create call below)
        vk("vkCreateDescriptorSetLayout", unsafe { vkCreateDescriptorSetLayout(d, &li, null(), &mut set_layout) })?;
        let sizes = [
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_ACCELERATION_STRUCTURE_KHR, descriptor_count: 1 },
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_STORAGE_BUFFER, descriptor_count: 5 },
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_UNIFORM_BUFFER, descriptor_count: 1 },
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_STORAGE_IMAGE, descriptor_count: SLOTS },
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: TEXTURES as u32 + SLOTS },
        ];
        let pi = VkDescriptorPoolCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, p_next: null(), flags: 0, max_sets: 1, pool_size_count: sizes.len() as u32, p_pool_sizes: sizes.as_ptr() };
        let mut pool = 0u64;
        // SAFETY: as above
        vk("vkCreateDescriptorPool", unsafe { vkCreateDescriptorPool(d, &pi, null(), &mut pool) })?;
        let si = VkDescriptorSetAllocateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, p_next: null(), descriptor_pool: pool, descriptor_set_count: 1, p_set_layouts: &set_layout };
        let mut set = 0u64;
        // SAFETY: as above
        vk("vkAllocateDescriptorSets", unsafe { vkAllocateDescriptorSets(d, &si, &mut set) })?;
        let range = VkPushConstantRange { stage_flags: SHADER_STAGE_COMPUTE_BIT, offset: 0, size: 32 };
        let pl = VkPipelineLayoutCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, p_next: null(), flags: 0, set_layout_count: 1, p_set_layouts: &set_layout, push_constant_range_count: 1, p_push_constant_ranges: &range };
        let mut layout = 0u64;
        // SAFETY: as above
        vk("vkCreatePipelineLayout", unsafe { vkCreatePipelineLayout(d, &pl, null(), &mut layout) })?;
        let mut pipes = [0u64; PASSES];
        let codes: [&[u32]; PASSES] = [&spv::TRACE, &spv::STEADY, &spv::SMOOTH, &spv::JOIN, &spv::GLOW, &spv::SHOW];
        for (p, code) in pipes.iter_mut().zip(codes) {
            let mi = VkShaderModuleCreateInfo { s_type: STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, p_next: null(), flags: 0, code_size: code.len() * 4, p_code: code.as_ptr() };
            let mut module = 0u64;
            // SAFETY: whole words of SPIR-V
            vk("vkCreateShaderModule", unsafe { vkCreateShaderModule(d, &mi, null(), &mut module) })?;
            let stage = VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: SHADER_STAGE_COMPUTE_BIT, module, p_name: b"main\0".as_ptr(), p_specialization_info: null() };
            let ci = VkComputePipelineCreateInfo { s_type: STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, p_next: null(), flags: 0, stage, layout, base_pipeline_handle: 0, base_pipeline_index: -1 };
            // SAFETY: as above; the module is not needed after the pipeline is made
            unsafe {
                vk("vkCreateComputePipelines", vkCreateComputePipelines(d, 0, 1, &ci, null(), p))?;
                vkDestroyShaderModule(d, module, null());
            }
        }
        let cmd = gpu.command_buffer()?;
        let fi = VkFenceCreateInfo { s_type: STRUCTURE_TYPE_FENCE_CREATE_INFO, p_next: null(), flags: 0 };
        let mut fence = 0u64;
        // SAFETY: as above
        vk("vkCreateFence", unsafe { vkCreateFence(d, &fi, null(), &mut fence) })?;
        let qi = VkQueryPoolCreateInfo { s_type: STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO, p_next: null(), flags: 0, query_type: QUERY_TYPE_TIMESTAMP, query_count: MARKS, pipeline_statistics: 0 };
        let mut marks = 0u64;
        // SAFETY: as above
        vk("vkCreateQueryPool", unsafe { vkCreateQueryPool(d, &qi, null(), &mut marks) })?;
        let uniform = gpu.buffer(FRAME_BYTES, BUFFER_USAGE_UNIFORM_BUFFER_BIT, false, false)?;
        let label_at = gpu.buffer(LABEL_BYTES as u64, BUFFER_USAGE_TRANSFER_SRC_BIT, false, false)?;
        let mut t = Tracer { gpu, width, height, still: 0, triangles: 0, micros: [0.0; 6], frame: 0, set_layout, layout, pipes, set, cmd, fence, got: 0, pending: false, marks, uniform, pictures: Vec::new(), textures: Vec::new(), keep: Vec::new(), trees: Vec::new(), lights: 0, room: scene.room, chain: None, vsync: true, last: None, label: (0, 0, Vec::new()), label_at };
        t.got = t.semaphore()?;
        t.load(scene)?;
        t.make_pictures()?;
        Ok(t)
    }

    fn semaphore(&self) -> Result<u64, String> {
        let si = VkSemaphoreCreateInfo { s_type: STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, p_next: null(), flags: 0 };
        let mut s = 0u64;
        // SAFETY: a live device
        vk("vkCreateSemaphore", unsafe { vkCreateSemaphore(self.gpu.device, &si, null(), &mut s) })?;
        Ok(s)
    }

    fn sampler(&self, repeat: bool) -> Result<u64, String> {
        let mode = if repeat { SAMPLER_ADDRESS_MODE_REPEAT } else { SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE };
        let ci = VkSamplerCreateInfo { s_type: STRUCTURE_TYPE_SAMPLER_CREATE_INFO, p_next: null(), flags: 0, mag_filter: FILTER_LINEAR, min_filter: FILTER_LINEAR, mipmap_mode: SAMPLER_MIPMAP_MODE_LINEAR, address_mode_u: mode, address_mode_v: mode, address_mode_w: mode, mip_lod_bias: if repeat { -0.5 } else { 0.0 }, anisotropy_enable: repeat as u32, max_anisotropy: if repeat { 8.0 } else { 1.0 }, compare_enable: 0, compare_op: COMPARE_OP_NEVER, min_lod: 0.0, max_lod: 16.0, border_color: BORDER_COLOR_FLOAT_TRANSPARENT_BLACK, unnormalized_coordinates: 0 };
        let mut s = 0u64;
        // SAFETY: a live device
        vk("vkCreateSampler", unsafe { vkCreateSampler(self.gpu.device, &ci, null(), &mut s) })?;
        Ok(s)
    }

    fn write_buffers(&self, binding: u32, kind: u32, b: &Buffer) {
        let bi = VkDescriptorBufferInfo { buffer: b.handle, offset: 0, range: WHOLE_SIZE };
        let w = VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: null(), dst_set: self.set, dst_binding: binding, dst_array_element: 0, descriptor_count: 1, descriptor_type: kind, p_image_info: null(), p_buffer_info: &bi, p_texel_buffer_view: null() };
        // SAFETY: no frame that uses the set is under way
        unsafe { vkUpdateDescriptorSets(self.gpu.device, 1, &w, 0, null()) };
    }

    fn write_images(&self, binding: u32, kind: u32, infos: &[VkDescriptorImageInfo]) {
        let w = VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: null(), dst_set: self.set, dst_binding: binding, dst_array_element: 0, descriptor_count: infos.len() as u32, descriptor_type: kind, p_image_info: infos.as_ptr(), p_buffer_info: null(), p_texel_buffer_view: null() };
        // SAFETY: no frame that uses the set is under way
        unsafe { vkUpdateDescriptorSets(self.gpu.device, 1, &w, 0, null()) };
    }

    // Puts data into a new buffer on the card and keeps it as long as the tracer lives.
    fn put(&mut self, data: &[u8], usage: u32) -> Result<Buffer, String> {
        let b = self.gpu.buffer(data.len() as u64, usage | BUFFER_USAGE_TRANSFER_DST_BIT, true, false)?;
        self.gpu.fill(&b, 0, data)?;
        self.keep.push(b);
        Ok(b)
    }

    fn load(&mut self, scene: &Scene) -> Result<(), String> {
        let (mut verts, mut index, mut geos, mut mats): (Vec<Vertex>, Vec<u32>, Vec<Geo>, Vec<Material>) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut base = Vec::new(); // of each model: first vertex, first index, first group
        for m in scene.models.iter() {
            base.push((verts.len() as u32, index.len() as u32, geos.len() as u32));
            let (mat0, tex0) = (mats.len() as u32, self.textures.len() as i32);
            for g in m.groups.iter() {
                let see = m.mats.get(g.mat as usize).ok_or("a group without a material")?.transmission > 0.0;
                geos.push(Geo { verts: verts.len() as u32, first: index.len() as u32 + g.first, mat: mat0 + g.mat, flags: see as u32 });
            }
            for t in m.mats.iter() {
                let mut t = *t;
                for x in [&mut t.base_tex, &mut t.normal_tex, &mut t.orm_tex] {
                    if *x != NO_TEXTURE {
                        *x += tex0;
                    }
                }
                mats.push(t);
            }
            for t in m.texs.iter() {
                let format = [FORMAT_BC7_SRGB_BLOCK, FORMAT_BC7_UNORM_BLOCK, FORMAT_BC5_UNORM_BLOCK][(t.format - 1) as usize];
                let p = self.gpu.picture(t.width, t.height, t.mips, format, IMAGE_USAGE_SAMPLED_BIT | IMAGE_USAGE_TRANSFER_DST_BIT, false)?;
                self.gpu.fill_picture(&p, t.mips, &t.data)?;
                self.textures.push(p);
            }
            verts.extend_from_slice(&m.verts);
            index.extend_from_slice(&m.index);
        }
        if self.textures.is_empty() || self.textures.len() > TEXTURES {
            return Err(format!("{} textures; the set holds 1 to {}", self.textures.len(), TEXTURES));
        }
        let built = BUFFER_USAGE_SHADER_DEVICE_ADDRESS_BIT | BUFFER_USAGE_ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_BIT_KHR;
        let vb = self.put(bytes(&verts), BUFFER_USAGE_STORAGE_BUFFER_BIT | built)?;
        let ib = self.put(bytes(&index), BUFFER_USAGE_STORAGE_BUFFER_BIT | built)?;
        let gb = self.put(bytes(&geos), BUFFER_USAGE_STORAGE_BUFFER_BIT)?;
        let mb = self.put(bytes(&mats), BUFFER_USAGE_STORAGE_BUFFER_BIT)?;
        self.lights = scene.lights.len() as u32;
        let none = [Light::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0), [0.0; 3], false)];
        let lb = self.put(bytes(if scene.lights.is_empty() { &none } else { &scene.lights }), BUFFER_USAGE_STORAGE_BUFFER_BIT)?;
        self.gpu.finish()?;
        // ---- a tree of boxes for each model, then one for the places they stand at ----
        for (m, b) in scene.models.iter().zip(base.iter()) {
            let mut shapes = Vec::new();
            let mut ranges = Vec::new();
            for g in m.groups.iter() {
                let see = m.mats[g.mat as usize].transmission > 0.0;
                let tri = VkAccelerationStructureGeometryTrianglesDataKHR { s_type: STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_TRIANGLES_DATA_KHR, p_next: null(), vertex_format: FORMAT_R32G32B32_SFLOAT, vertex_data: vb.address + b.0 as u64 * 32, vertex_stride: 32, max_vertex: (m.verts.len() as u32).max(1) - 1, index_type: INDEX_TYPE_UINT32, index_data: ib.address + (b.1 + g.first) as u64 * 4, transform_data: 0 };
                shapes.push(VkAccelerationStructureGeometryKHR { s_type: STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_KHR, p_next: null(), geometry_type: GEOMETRY_TYPE_TRIANGLES_KHR, geometry: VkAccelerationStructureGeometryDataKHR { triangles: tri }, flags: if see { 0 } else { GEOMETRY_OPAQUE_BIT_KHR } });
                ranges.push(VkAccelerationStructureBuildRangeInfoKHR { primitive_count: g.count / 3, primitive_offset: 0, first_vertex: 0, transform_offset: 0 });
            }
            let t = self.tree(ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL_KHR, &shapes, &ranges)?;
            self.trees.push(t);
        }
        let mut inst = Vec::new();
        for p in scene.places.iter() {
            let t = self.trees.get(p.model).ok_or("a place for a model that is not there")?;
            self.triangles += scene.models[p.model].index.len() as u64 / 3;
            inst.push(VkAccelerationStructureInstanceKHR { transform: p.rows, index_and_mask: base[p.model].2 | 0xff000000, offset_and_flags: GEOMETRY_INSTANCE_TRIANGLE_FACING_CULL_DISABLE_BIT_KHR << 24, acceleration_structure_reference: t.address });
        }
        let pb = self.put(bytes(&inst), built)?;
        self.gpu.finish()?;
        let data = VkAccelerationStructureGeometryInstancesDataKHR { s_type: STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_INSTANCES_DATA_KHR, p_next: null(), array_of_pointers: 0, data: pb.address };
        let shape = VkAccelerationStructureGeometryKHR { s_type: STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_KHR, p_next: null(), geometry_type: GEOMETRY_TYPE_INSTANCES_KHR, geometry: VkAccelerationStructureGeometryDataKHR { instances: data }, flags: 0 };
        let range = VkAccelerationStructureBuildRangeInfoKHR { primitive_count: inst.len() as u32, primitive_offset: 0, first_vertex: 0, transform_offset: 0 };
        let top = self.tree(ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL_KHR, &[shape], &[range])?;
        // ---- into the set ----
        let ai = VkWriteDescriptorSetAccelerationStructureKHR { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET_ACCELERATION_STRUCTURE_KHR, p_next: null(), acceleration_structure_count: 1, p_acceleration_structures: &top.handle };
        let w = VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: &ai as *const _ as *const u8, dst_set: self.set, dst_binding: 0, dst_array_element: 0, descriptor_count: 1, descriptor_type: DESCRIPTOR_TYPE_ACCELERATION_STRUCTURE_KHR, p_image_info: null(), p_buffer_info: null(), p_texel_buffer_view: null() };
        // SAFETY: the tree is built and lives as long as the tracer
        unsafe { vkUpdateDescriptorSets(self.gpu.device, 1, &w, 0, null()) };
        self.trees.push(top);
        for (i, b) in [vb, ib, gb, mb, lb].iter().enumerate() {
            self.write_buffers(1 + i as u32, DESCRIPTOR_TYPE_STORAGE_BUFFER, b);
        }
        self.write_buffers(7, DESCRIPTOR_TYPE_UNIFORM_BUFFER, &self.uniform);
        let s = self.sampler(true)?;
        let infos: Vec<VkDescriptorImageInfo> = (0..TEXTURES).map(|i| VkDescriptorImageInfo { sampler: s, image_view: self.textures[if i < self.textures.len() { i } else { 0 }].view, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL }).collect();
        self.write_images(6, DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, &infos);
        Ok(())
    }

    fn tree(&mut self, kind: u32, shapes: &[VkAccelerationStructureGeometryKHR], ranges: &[VkAccelerationStructureBuildRangeInfoKHR]) -> Result<Tree, String> {
        let mut info = VkAccelerationStructureBuildGeometryInfoKHR { s_type: STRUCTURE_TYPE_ACCELERATION_STRUCTURE_BUILD_GEOMETRY_INFO_KHR, p_next: null(), type_: kind, flags: BUILD_ACCELERATION_STRUCTURE_PREFER_FAST_TRACE_BIT_KHR, mode: 0, src: 0, dst: 0, geometry_count: shapes.len() as u32, p_geometries: shapes.as_ptr(), pp_geometries: null(), scratch_data: 0 };
        let counts: Vec<u32> = ranges.iter().map(|r| r.primitive_count).collect();
        let mut size = VkAccelerationStructureBuildSizesInfoKHR { s_type: STRUCTURE_TYPE_ACCELERATION_STRUCTURE_BUILD_SIZES_INFO_KHR, p_next: null(), acceleration_structure_size: 0, update_scratch_size: 0, build_scratch_size: 0 };
        // SAFETY: as many counts as shapes
        unsafe { (self.gpu.as_sizes)(self.gpu.device, ACCELERATION_STRUCTURE_BUILD_TYPE_DEVICE_KHR, &info, counts.as_ptr(), &mut size) };
        let buffer = self.gpu.buffer(size.acceleration_structure_size, BUFFER_USAGE_ACCELERATION_STRUCTURE_STORAGE_BIT_KHR | BUFFER_USAGE_SHADER_DEVICE_ADDRESS_BIT, true, false)?;
        let ci = VkAccelerationStructureCreateInfoKHR { s_type: STRUCTURE_TYPE_ACCELERATION_STRUCTURE_CREATE_INFO_KHR, p_next: null(), create_flags: 0, buffer: buffer.handle, offset: 0, size: size.acceleration_structure_size, type_: kind, device_address: 0 };
        let mut handle = 0u64;
        // SAFETY: a buffer of the size the driver asked for
        vk("vkCreateAccelerationStructureKHR", unsafe { (self.gpu.create_as)(self.gpu.device, &ci, null(), &mut handle) })?;
        // (256: more than any card's alignment for it)
        let scratch = self.gpu.buffer(size.build_scratch_size + 256, BUFFER_USAGE_STORAGE_BUFFER_BIT | BUFFER_USAGE_SHADER_DEVICE_ADDRESS_BIT, true, false)?;
        info.dst = handle;
        info.scratch_data = scratch.address.div_ceil(256) * 256;
        let c = self.gpu.begin()?;
        self.gpu.barrier(c);
        let p = ranges.as_ptr();
        // SAFETY: what is built from lies on the card since the last `finish`, and the scratch lives until the next
        unsafe { (self.gpu.build_as)(c, 1, &info, &p) };
        self.gpu.barrier(c);
        self.gpu.finish()?;
        self.gpu.free(scratch);
        let ai = VkAccelerationStructureDeviceAddressInfoKHR { s_type: STRUCTURE_TYPE_ACCELERATION_STRUCTURE_DEVICE_ADDRESS_INFO_KHR, p_next: null(), acceleration_structure: handle };
        // SAFETY: the tree just made
        let address = unsafe { (self.gpu.as_address)(self.gpu.device, &ai) };
        Ok(Tree { handle, buffer, address })
    }

    fn make_pictures(&mut self) -> Result<(), String> {
        for p in std::mem::take(&mut self.pictures) {
            self.gpu.free_picture(p);
        }
        let usage = IMAGE_USAGE_STORAGE_BIT | IMAGE_USAGE_SAMPLED_BIT | IMAGE_USAGE_TRANSFER_SRC_BIT | IMAGE_USAGE_TRANSFER_DST_BIT;
        for i in 0..PICTURES {
            let (mut w, mut h, mut format) = (self.width, self.height, FORMAT_R16G16B16A16_SFLOAT);
            if (BLOOM..BLOOM + LEVELS).contains(&i) {
                w = (w >> (i - BLOOM + 1)).max(1);
                h = (h >> (i - BLOOM + 1)).max(1);
            }
            match i {
                4 | 5 | 14 | 15 | 25 | 34 => format = FORMAT_R32G32B32A32_SFLOAT, // places, moments, the sum
                EYE => (w, h, format) = (1, 1, FORMAT_R32G32B32A32_SFLOAT),
                OUT => format = FORMAT_R8G8B8A8_UNORM,
                _ => {}
            }
            let p = self.gpu.picture(w, h, 1, format, usage, true)?;
            self.pictures.push(p);
            let c = self.gpu.begin()?;
            self.gpu.layout(c, p.handle, 1, IMAGE_LAYOUT_UNDEFINED, IMAGE_LAYOUT_GENERAL);
            let r = whole(1);
            // SAFETY: a picture in the general layout
            unsafe { vkCmdClearColorImage(c, p.handle, IMAGE_LAYOUT_GENERAL, &VkClearValue { v: [0.0; 4] }, 1, &r) };
        }
        self.gpu.finish()?;
        let s = self.sampler(false)?;
        let infos: Vec<VkDescriptorImageInfo> = (0..SLOTS as usize).map(|i| VkDescriptorImageInfo { sampler: s, image_view: self.pictures[i.min(PICTURES - 1)].view, image_layout: IMAGE_LAYOUT_GENERAL }).collect();
        self.write_images(8, DESCRIPTOR_TYPE_STORAGE_IMAGE, &infos);
        self.write_images(9, DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, &infos);
        self.last = None;
        self.still = 0;
        Ok(())
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        if (width, height) == (self.width, self.height) || width == 0 || height == 0 {
            return Ok(());
        }
        self.settle()?;
        self.width = width;
        self.height = height;
        self.make_pictures()
    }

    // Waits for the frame under way and reads its times.
    fn settle(&mut self) -> Result<(), String> {
        if !self.pending {
            return Ok(());
        }
        self.pending = false;
        let mut t = [0u64; MARKS as usize];
        // SAFETY: the fence of the frame sent off last; then the marks it wrote
        unsafe {
            vk("vkWaitForFences", vkWaitForFences(self.gpu.device, 1, &self.fence, 1, u64::MAX))?;
            vk("vkResetFences", vkResetFences(self.gpu.device, 1, &self.fence))?;
            vkGetQueryPoolResults(self.gpu.device, self.marks, 0, MARKS, std::mem::size_of_val(&t), t.as_mut_ptr() as *mut _, 8, QUERY_RESULT_64_BIT);
        }
        for i in 0..6 {
            self.micros[i] = t[i + 1].saturating_sub(t[i]) as f32 * self.gpu.period / 1000.0;
        }
        Ok(())
    }

    // Lines of text over the window's upper left corner from the next frame on (or the picture's, without a window); none takes them away.
    pub fn label(&mut self, lines: &[String], size: usize) {
        let (w, h, p) = crate::words::picture(lines, size);
        self.label = if lines.is_empty() || p.len() > LABEL_BYTES { (0, 0, Vec::new()) } else { (w as u32, h as u32, p) };
    }

    fn lay_label(&self, c: VkCommandBuffer, image: u64, layout: u32, w: u32, h: u32) {
        let edge = 12;
        if self.label.0 == 0 || w <= edge || h <= edge {
            return;
        }
        let extent = VkExtent3D { width: self.label.0.min(w - edge), height: self.label.1.min(h - edge), depth: 1 };
        let r = VkBufferImageCopy { buffer_offset: 0, buffer_row_length: self.label.0, buffer_image_height: self.label.1, image_subresource: VkImageSubresourceLayers { aspect_mask: IMAGE_ASPECT_COLOR_BIT, mip_level: 0, base_array_layer: 0, layer_count: 1 }, image_offset: VkOffset3D { x: edge as i32, y: edge as i32, z: 0 }, image_extent: extent };
        self.gpu.barrier(c);
        // SAFETY: the buffer holds the label whole, and the piece lies inside the picture
        unsafe { vkCmdCopyBufferToImage(c, self.label_at.handle, image, layout, 1, &r) };
        self.gpu.barrier(c);
    }

    fn write_frame(&mut self, v: &View, sky: &Sky, q: &Quality) {
        if self.last.map_or(true, |(a, b)| a.key() != v.key() || b.key() != sky.key()) {
            self.still = 0;
        }
        let aspect = self.width as f32 / self.height as f32;
        let axes = |v: &View| {
            let (cy, sy, cp, sp) = (cos(v.yaw), sin(v.yaw), cos(v.pitch), sin(v.pitch));
            let (fwd, right) = (Vec3::new(-sy * cp, sp, -cy * cp), Vec3::new(cy, 0.0, -sy));
            let half = tan(v.fov * 0.5);
            (fwd, right * (half * aspect), right.cross(fwd) * half)
        };
        let (fwd, right, up) = axes(v);
        let (pv, had) = match self.last {
            Some((p, _)) => (p, 1.0),
            None => (*v, 0.0),
        };
        let (pf, pr, pu) = axes(&pv);
        // places inside the pixel by a sequence that fills it evenly (R2)
        let n = (self.frame & 0xffff) as f32;
        let jitter = [(0.5 + n * 0.75487767).fract() - 0.5, (0.5 + n * 0.56984029).fract() - 0.5];
        let four = |a: Vec3, w: f32| [a.x, a.y, a.z, w];
        let c = |a: [f32; 3], w: f32| [a[0], a[1], a[2], w];
        let f: [[f32; 4]; 16] = [
            four(v.eye, 2.0 * tan(v.fov * 0.5) / self.height as f32 * 0.5),
            four(right, self.width as f32),
            four(up, self.height as f32),
            four(fwd, self.frame as f32),
            four(pv.eye, had),
            four(pr, 0.0),
            four(pu, 0.0),
            four(pf, 0.0),
            [jitter[0], jitter[1], self.still as f32, q.paths as f32],
            four(sky.sun.normalized(), 0.0075),
            c(sky.sun_light, sky.dust),
            c(sky.zenith, sky.strength),
            c(sky.horizon, self.lights as f32),
            [v.lens, v.focus, q.stops, q.bounces as f32],
            c(self.room[0], 0.0),
            c(self.room[1], q.show as f32),
        ];
        // SAFETY: 256 bytes into a mapped buffer of that size that no frame reads now
        unsafe { std::ptr::copy_nonoverlapping(f.as_ptr() as *const u8, self.uniform.mapped, FRAME_BYTES as usize) };
        self.last = Some((*v, *sky));
    }

    fn pass(&self, c: VkCommandBuffer, pipe: usize, a: [i32; 4], b: [i32; 4], w: u32, h: u32) {
        let push = [a, b];
        // SAFETY: a command buffer that is being recorded; the set and the push constants are the layout's
        unsafe {
            vkCmdBindPipeline(c, PIPELINE_BIND_POINT_COMPUTE, self.pipes[pipe]);
            vkCmdPushConstants(c, self.layout, SHADER_STAGE_COMPUTE_BIT, 0, 32, push.as_ptr() as *const u8);
            vkCmdDispatch(c, w.div_ceil(8), h.div_ceil(8), 1);
        }
        self.gpu.barrier(c);
    }

    // Draws a frame; with a window (width, height of it) also shows it. False: the window has no area now.
    pub fn frame(&mut self, v: &View, sky: &Sky, q: &Quality, window: Option<(u32, u32)>) -> Result<bool, String> {
        self.settle()?;
        let mut target = None;
        if let Some((w, h)) = window {
            if w == 0 || h == 0 {
                return Ok(false);
            }
            if self.chain.as_ref().map_or(true, |c| c.width != w || c.height != h) {
                self.make_chain(w, h)?;
            }
            let c = self.chain.as_ref().ok_or("no swapchain")?;
            let mut i = 0u32;
            // SAFETY: a live swapchain and a semaphore nobody waits for
            let r = unsafe { vkAcquireNextImageKHR(self.gpu.device, c.handle, u64::MAX, self.got, 0, &mut i) };
            if r == ERROR_OUT_OF_DATE_KHR {
                self.make_chain(w, h)?;
                return Ok(true);
            }
            if r != SUBOPTIMAL_KHR {
                vk("vkAcquireNextImageKHR", r)?;
            }
            target = Some((i, c.images[i as usize], c.done[i as usize], c.handle, c.width, c.height));
        }
        self.write_frame(v, sky, q);
        // SAFETY: label() keeps it within the mapped buffer, which no frame reads now (settle)
        unsafe { std::ptr::copy_nonoverlapping(self.label.2.as_ptr(), self.label_at.mapped, self.label.2.len()) };
        let c = self.cmd;
        let bi = VkCommandBufferBeginInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, p_next: null(), flags: COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, p_inheritance_info: null() };
        let mark = |n: u32| {
            // SAFETY: a pool with room for it
            unsafe { vkCmdWriteTimestamp(c, PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, self.marks, n) }
        };
        // SAFETY: the frame that used it last is done (settle)
        unsafe {
            vk("vkBeginCommandBuffer", vkBeginCommandBuffer(c, &bi))?;
            vkCmdResetQueryPool(c, self.marks, 0, MARKS);
            vkCmdBindDescriptorSets(c, PIPELINE_BIND_POINT_COMPUTE, self.layout, 0, 1, &self.set, 0, null());
        }
        self.gpu.barrier(c);
        let (w, h, now) = (self.width, self.height, (self.frame & 1) as i32);
        mark(0);
        self.pass(c, 0, [now, 0, 0, 0], [0; 4], w, h);
        mark(1);
        self.pass(c, 1, [now, 0, 0, 0], [0; 4], w, h);
        mark(2);
        for i in 0..5 {
            self.pass(c, 2, [now, i & 1, 0, 0], [i, 0, 0, 0], w, h);
        }
        mark(3);
        self.pass(c, 3, [now, 1, 0, 0], [0; 4], w, h);
        mark(4);
        let level = |i: usize| (self.pictures[i].width, self.pictures[i].height);
        for i in 0..LEVELS {
            let (from, to) = (if i == 0 { HDR } else { BLOOM + i - 1 }, BLOOM + i);
            self.pass(c, 4, [now, from as i32, to as i32, 0], [0; 4], level(to).0, level(to).1);
        }
        self.pass(c, 4, [now, (BLOOM + LEVELS - 1) as i32, 0, 0], [2, 0, 0, 0], 1, 1);
        for i in (0..LEVELS - 1).rev() {
            self.pass(c, 4, [now, (BLOOM + i + 1) as i32, (BLOOM + i) as i32, 0], [1, 0, 0, 0], level(BLOOM + i).0, level(BLOOM + i).1);
        }
        mark(5);
        self.pass(c, 5, [now, 0, 0, 0], [0; 4], w, h);
        mark(6);
        if let Some((_, image, _, _, tw, th)) = target {
            self.gpu.layout(c, image, 1, IMAGE_LAYOUT_UNDEFINED, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL);
            let l = VkImageSubresourceLayers { aspect_mask: IMAGE_ASPECT_COLOR_BIT, mip_level: 0, base_array_layer: 0, layer_count: 1 };
            let zero = VkOffset3D { x: 0, y: 0, z: 0 };
            let b = VkImageBlit { src_subresource: l, src_offsets: [zero, VkOffset3D { x: w as i32, y: h as i32, z: 1 }], dst_subresource: l, dst_offsets: [zero, VkOffset3D { x: tw as i32, y: th as i32, z: 1 }] };
            // SAFETY: both pictures are in the layouts named
            unsafe { vkCmdBlitImage(c, self.pictures[OUT].handle, IMAGE_LAYOUT_GENERAL, image, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &b, FILTER_LINEAR) };
            self.lay_label(c, image, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, tw, th);
            self.gpu.layout(c, image, 1, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, IMAGE_LAYOUT_PRESENT_SRC_KHR);
        } else {
            self.lay_label(c, self.pictures[OUT].handle, IMAGE_LAYOUT_GENERAL, w, h);
        }
        let stage = PIPELINE_STAGE_TRANSFER_BIT | PIPELINE_STAGE_COMPUTE_SHADER_BIT;
        let done = target.map_or(0, |t| t.2);
        let shown = target.is_some() as u32;
        let si = VkSubmitInfo { s_type: STRUCTURE_TYPE_SUBMIT_INFO, p_next: null(), wait_semaphore_count: shown, p_wait_semaphores: &self.got, p_wait_dst_stage_mask: &stage, command_buffer_count: 1, p_command_buffers: &c, signal_semaphore_count: shown, p_signal_semaphores: &done };
        // SAFETY: a recorded command buffer; the fence is not in use (settle)
        unsafe {
            vk("vkEndCommandBuffer", vkEndCommandBuffer(c))?;
            vk("vkQueueSubmit", vkQueueSubmit(self.gpu.queue, 1, &si, self.fence))?;
        }
        self.pending = true;
        self.frame += 1;
        self.still += 1;
        if let Some((i, _, _, chain, tw, th)) = target {
            let pi = VkPresentInfoKHR { s_type: STRUCTURE_TYPE_PRESENT_INFO_KHR, p_next: null(), wait_semaphore_count: 1, p_wait_semaphores: &done, swapchain_count: 1, p_swapchains: &chain, p_image_indices: &i, p_results: std::ptr::null_mut() };
            // SAFETY: the image acquired above
            let r = unsafe { vkQueuePresentKHR(self.gpu.queue, &pi) };
            if r == ERROR_OUT_OF_DATE_KHR || r == SUBOPTIMAL_KHR {
                self.make_chain(tw, th)?;
            } else {
                vk("vkQueuePresentKHR", r)?;
            }
        }
        Ok(true)
    }

    fn make_chain(&mut self, w: u32, h: u32) -> Result<(), String> {
        self.settle()?;
        self.gpu.wait();
        let g = &self.gpu;
        // SAFETY: plain data the driver fills
        let mut caps: VkSurfaceCapabilitiesKHR = unsafe { std::mem::zeroed() };
        // SAFETY: a live surface
        vk("vkGetPhysicalDeviceSurfaceCapabilitiesKHR", unsafe { vkGetPhysicalDeviceSurfaceCapabilitiesKHR(g.phys, g.surface, &mut caps) })?;
        let mut ok = 0u32;
        // SAFETY: as above
        vk("vkGetPhysicalDeviceSurfaceSupportKHR", unsafe { vkGetPhysicalDeviceSurfaceSupportKHR(g.phys, g.family, g.surface, &mut ok) })?;
        if ok == 0 {
            return Err("the graphics card cannot draw to this window".to_string());
        }
        let extent = if caps.current_extent.width != u32::MAX { caps.current_extent } else { VkExtent2D { width: w, height: h } };
        let mut n = 0u32;
        // SAFETY: the count first, then as many
        unsafe { vkGetPhysicalDeviceSurfacePresentModesKHR(g.phys, g.surface, &mut n, std::ptr::null_mut()) };
        let mut modes = vec![0u32; n as usize];
        // SAFETY: room for n
        unsafe { vkGetPhysicalDeviceSurfacePresentModesKHR(g.phys, g.surface, &mut n, modes.as_mut_ptr()) };
        let mode = if !self.vsync && modes.contains(&PRESENT_MODE_IMMEDIATE_KHR) {
            PRESENT_MODE_IMMEDIATE_KHR
        } else if modes.contains(&PRESENT_MODE_MAILBOX_KHR) {
            PRESENT_MODE_MAILBOX_KHR // (never torn, and a frame that comes late costs itself only)
        } else {
            PRESENT_MODE_FIFO_KHR
        };
        let count = if caps.max_image_count > 0 { 3.min(caps.max_image_count) } else { 3 }.max(caps.min_image_count);
        let old = self.chain.take();
        let ci = VkSwapchainCreateInfoKHR { s_type: STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR, p_next: null(), flags: 0, surface: g.surface, min_image_count: count, image_format: FORMAT_B8G8R8A8_UNORM, image_color_space: COLOR_SPACE_SRGB_NONLINEAR_KHR, image_extent: extent, image_array_layers: 1, image_usage: IMAGE_USAGE_TRANSFER_DST_BIT, image_sharing_mode: SHARING_MODE_EXCLUSIVE, queue_family_index_count: 0, p_queue_family_indices: null(), pre_transform: caps.current_transform, composite_alpha: COMPOSITE_ALPHA_OPAQUE_BIT_KHR, present_mode: mode, clipped: 1, old_swapchain: old.as_ref().map_or(0, |c| c.handle) };
        let mut handle = 0u64;
        // SAFETY: the structures live for the call; the old chain is done with (waited for above)
        vk("vkCreateSwapchainKHR", unsafe { vkCreateSwapchainKHR(g.device, &ci, null(), &mut handle) })?;
        if let Some(o) = old {
            for s in o.done {
                // SAFETY: nothing waits for it any more
                unsafe { vkDestroySemaphore(g.device, s, null()) };
            }
            // SAFETY: as above
            unsafe { vkDestroySwapchainKHR(g.device, o.handle, null()) };
        }
        let mut n = 0u32;
        // SAFETY: the count first, then as many
        vk("vkGetSwapchainImagesKHR", unsafe { vkGetSwapchainImagesKHR(g.device, handle, &mut n, std::ptr::null_mut()) })?;
        let mut images = vec![0u64; n as usize];
        // SAFETY: room for n
        vk("vkGetSwapchainImagesKHR", unsafe { vkGetSwapchainImagesKHR(g.device, handle, &mut n, images.as_mut_ptr()) })?;
        let mut done = Vec::new();
        for _ in 0..n {
            done.push(self.semaphore()?);
        }
        self.chain = Some(Chain { handle, images, done, width: extent.width, height: extent.height });
        Ok(())
    }

    // The finished picture, four bytes a pixel, rows from the top.
    pub fn read(&mut self) -> Result<Vec<u8>, String> {
        self.settle()?;
        let size = self.width as u64 * self.height as u64 * 4;
        let b = self.gpu.buffer(size, BUFFER_USAGE_TRANSFER_DST_BIT, false, true)?;
        let c = self.gpu.begin()?;
        self.gpu.barrier(c);
        let r = VkBufferImageCopy { buffer_offset: 0, buffer_row_length: 0, buffer_image_height: 0, image_subresource: VkImageSubresourceLayers { aspect_mask: IMAGE_ASPECT_COLOR_BIT, mip_level: 0, base_array_layer: 0, layer_count: 1 }, image_offset: VkOffset3D { x: 0, y: 0, z: 0 }, image_extent: VkExtent3D { width: self.width, height: self.height, depth: 1 } };
        // SAFETY: a buffer of the picture's size
        unsafe { vkCmdCopyImageToBuffer(c, self.pictures[OUT].handle, IMAGE_LAYOUT_GENERAL, b.handle, 1, &r) };
        self.gpu.finish()?;
        let mut out = vec![0u8; size as usize];
        // SAFETY: the card is done writing; the ranges are that long
        unsafe { std::ptr::copy_nonoverlapping(b.mapped, out.as_mut_ptr(), out.len()) };
        self.gpu.free(b);
        Ok(out)
    }

    // Would the next frame only add to the sum?
    pub fn unchanged(&self, v: &View, sky: &Sky) -> bool {
        self.last.map_or(false, |(a, b)| a.key() == v.key() && b.key() == sky.key())
    }

    // Forgets the frames so far: the next one starts the sum anew (after the light or the quality was changed).
    pub fn restart(&mut self) {
        self.still = 0;
    }
}

impl Drop for Tracer {
    fn drop(&mut self) {
        self.gpu.wait();
        for t in self.trees.iter() {
            // SAFETY: the card is idle
            unsafe { (self.gpu.destroy_as)(self.gpu.device, t.handle, null()) };
        }
        // the rest goes with the process, which ends with its tracer
        let _ = (self.set_layout, self.trees.iter().map(|t| t.buffer.size).sum::<u64>());
    }
}
