// fangvk::sys - hand-written bindings for the part of Vulkan 1.0 that fangvk uses: handles, #[repr(C)] structs, constants and
// the functions of libvulkan.so.1. Written from the Vulkan specification and checked against the system header by
// tools/check-vk-layout.sh, which compares size_of / align_of of every struct and the value of every constant below with a C
// compiler's (a wrong layout would fail silently, so the check is part of the build). Rules for that check:
//   - a struct is `pub struct VkName` (same name as in C);
//   - a constant is `pub const NAME: ... = value;` and NAME is the C macro or enumerator without its `VK_` prefix; a constant
//     with no counterpart in the header says `// no-c` after it.
// The dispatchable handles are pointers in C and are usize here; the non-dispatchable ones are u64 on a 64-bit target.
#![allow(non_snake_case, non_camel_case_types, dead_code)]

pub type VkResult = i32;
pub type VkFlags = u32;
pub type VkBool32 = u32;
pub type VkDeviceSize = u64;

pub type VkInstance = usize;
pub type VkPhysicalDevice = usize;
pub type VkDevice = usize;
pub type VkQueue = usize;
pub type VkCommandBuffer = usize;

pub type VkDeviceMemory = u64;
pub type VkCommandPool = u64;
pub type VkBuffer = u64;
pub type VkImage = u64;
pub type VkImageView = u64;
pub type VkShaderModule = u64;
pub type VkPipeline = u64;
pub type VkPipelineLayout = u64;
pub type VkRenderPass = u64;
pub type VkFramebuffer = u64;
pub type VkFence = u64;
pub type VkSemaphore = u64;
pub type VkSurfaceKHR = u64;
pub type VkSwapchainKHR = u64;
pub type VkDebugUtilsMessengerEXT = u64;

// ---- results -------------------------------------------------------------------------------------------------------
pub const SUCCESS: i32 = 0;
pub const NOT_READY: i32 = 1;
pub const TIMEOUT: i32 = 2;
pub const INCOMPLETE: i32 = 5;
pub const ERROR_OUT_OF_HOST_MEMORY: i32 = -1;
pub const ERROR_OUT_OF_DEVICE_MEMORY: i32 = -2;
pub const ERROR_INITIALIZATION_FAILED: i32 = -3;
pub const ERROR_DEVICE_LOST: i32 = -4;
pub const ERROR_MEMORY_MAP_FAILED: i32 = -5;
pub const ERROR_LAYER_NOT_PRESENT: i32 = -6;
pub const ERROR_EXTENSION_NOT_PRESENT: i32 = -7;
pub const ERROR_FEATURE_NOT_PRESENT: i32 = -8;
pub const ERROR_INCOMPATIBLE_DRIVER: i32 = -9;
pub const ERROR_TOO_MANY_OBJECTS: i32 = -10;
pub const ERROR_FORMAT_NOT_SUPPORTED: i32 = -11;
pub const ERROR_FRAGMENTED_POOL: i32 = -12;
pub const SUBOPTIMAL_KHR: i32 = 1000001003;
pub const ERROR_SURFACE_LOST_KHR: i32 = -1000000000;
pub const ERROR_OUT_OF_DATE_KHR: i32 = -1000001004;

// ---- structure types -----------------------------------------------------------------------------------------------
pub const STRUCTURE_TYPE_APPLICATION_INFO: u32 = 0;
pub const STRUCTURE_TYPE_INSTANCE_CREATE_INFO: u32 = 1;
pub const STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO: u32 = 2;
pub const STRUCTURE_TYPE_DEVICE_CREATE_INFO: u32 = 3;
pub const STRUCTURE_TYPE_SUBMIT_INFO: u32 = 4;
pub const STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO: u32 = 5;
pub const STRUCTURE_TYPE_FENCE_CREATE_INFO: u32 = 8;
pub const STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO: u32 = 9;
pub const STRUCTURE_TYPE_BUFFER_CREATE_INFO: u32 = 12;
pub const STRUCTURE_TYPE_IMAGE_CREATE_INFO: u32 = 14;
pub const STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO: u32 = 15;
pub const STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO: u32 = 16;
pub const STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO: u32 = 17;
pub const STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO: u32 = 18;
pub const STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO: u32 = 19;
pub const STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO: u32 = 20;
pub const STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO: u32 = 22;
pub const STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO: u32 = 23;
pub const STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO: u32 = 24;
pub const STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO: u32 = 25;
pub const STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO: u32 = 26;
pub const STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO: u32 = 27;
pub const STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO: u32 = 28;
pub const STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO: u32 = 29;
pub const STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO: u32 = 30;
pub const STRUCTURE_TYPE_SAMPLER_CREATE_INFO: u32 = 31;
pub const STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO: u32 = 32;
pub const STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO: u32 = 33;
pub const STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO: u32 = 34;
pub const STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET: u32 = 35;
pub const STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO: u32 = 37;
pub const STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO: u32 = 38;
pub const STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO: u32 = 39;
pub const STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO: u32 = 40;
pub const STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO: u32 = 42;
pub const STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO: u32 = 43;
pub const STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER: u32 = 44;
pub const STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER: u32 = 45;
pub const STRUCTURE_TYPE_MEMORY_BARRIER: u32 = 46;
pub const STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR: u32 = 1000001000;
pub const STRUCTURE_TYPE_PRESENT_INFO_KHR: u32 = 1000001001;
pub const STRUCTURE_TYPE_XCB_SURFACE_CREATE_INFO_KHR: u32 = 1000005000;
pub const STRUCTURE_TYPE_DEBUG_UTILS_MESSENGER_CREATE_INFO_EXT: u32 = 1000128004;

// ---- version, names ------------------------------------------------------------------------------------------------
pub const API_VERSION_1_0: u32 = 4194304;
pub const NULL_HANDLE: u64 = 0; // no-c
pub const TRUE: u32 = 1;
pub const FALSE: u32 = 0;
pub const SUBPASS_EXTERNAL: u32 = 4294967295;
pub const QUEUE_FAMILY_IGNORED: u32 = 4294967295;
pub const WHOLE_SIZE: u64 = 18446744073709551615;

// ---- physical devices, queues, memory ------------------------------------------------------------------------------
pub const PHYSICAL_DEVICE_TYPE_OTHER: u32 = 0;
pub const PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU: u32 = 1;
pub const PHYSICAL_DEVICE_TYPE_DISCRETE_GPU: u32 = 2;
pub const PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU: u32 = 3;
pub const PHYSICAL_DEVICE_TYPE_CPU: u32 = 4;

pub const QUEUE_GRAPHICS_BIT: u32 = 1;
pub const QUEUE_COMPUTE_BIT: u32 = 2;

pub const MEMORY_PROPERTY_DEVICE_LOCAL_BIT: u32 = 1;
pub const MEMORY_PROPERTY_HOST_VISIBLE_BIT: u32 = 2;
pub const MEMORY_PROPERTY_HOST_COHERENT_BIT: u32 = 4;
pub const MEMORY_PROPERTY_HOST_CACHED_BIT: u32 = 8;

// ---- formats, images -----------------------------------------------------------------------------------------------
pub const FORMAT_R32G32B32_SFLOAT: u32 = 106;
pub const FORMAT_R32G32B32A32_SFLOAT: u32 = 109;
pub const FORMAT_R8_UNORM: u32 = 9;
pub const FORMAT_R8G8B8A8_UNORM: u32 = 37;
pub const FORMAT_B8G8R8A8_UNORM: u32 = 44;
pub const FORMAT_R32G32_SFLOAT: u32 = 103;
pub const FORMAT_R8G8B8A8_SNORM: u32 = 38;
pub const FORMAT_R16_UNORM: u32 = 70;
pub const FORMAT_R16G16B16A16_UNORM: u32 = 91;
pub const FORMAT_R16G16B16A16_SFLOAT: u32 = 97;
pub const FORMAT_R32_SFLOAT: u32 = 100;
pub const FORMAT_D32_SFLOAT: u32 = 126;
pub const FORMAT_D32_SFLOAT_S8_UINT: u32 = 130;

pub const FORMAT_FEATURE_SAMPLED_IMAGE_BIT: u32 = 1;
pub const FORMAT_FEATURE_TRANSFER_SRC_BIT: u32 = 16384;
pub const FORMAT_FEATURE_TRANSFER_DST_BIT: u32 = 32768;
pub const FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT: u32 = 512;
pub const FORMAT_FEATURE_COLOR_ATTACHMENT_BIT: u32 = 128;
pub const FORMAT_FEATURE_BLIT_SRC_BIT: u32 = 1024;
pub const FORMAT_FEATURE_BLIT_DST_BIT: u32 = 2048;
pub const FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT: u32 = 4096;

pub const IMAGE_TYPE_2D: u32 = 1;
pub const IMAGE_VIEW_TYPE_2D: u32 = 1;
pub const IMAGE_TILING_OPTIMAL: u32 = 0;
pub const IMAGE_LAYOUT_UNDEFINED: u32 = 0;
pub const IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL: u32 = 2;
pub const IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL: u32 = 3;
pub const IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL: u32 = 4;
pub const IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL: u32 = 5;
pub const IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL: u32 = 6;
pub const IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL: u32 = 7;
pub const IMAGE_LAYOUT_PRESENT_SRC_KHR: u32 = 1000001002;

pub const IMAGE_USAGE_TRANSFER_SRC_BIT: u32 = 1;
pub const IMAGE_USAGE_TRANSFER_DST_BIT: u32 = 2;
pub const IMAGE_USAGE_SAMPLED_BIT: u32 = 4;
pub const IMAGE_USAGE_COLOR_ATTACHMENT_BIT: u32 = 16;
pub const IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT: u32 = 32;
pub const IMAGE_USAGE_INPUT_ATTACHMENT_BIT: u32 = 128;

pub const IMAGE_ASPECT_COLOR_BIT: u32 = 1;
pub const IMAGE_ASPECT_DEPTH_BIT: u32 = 2;
pub const IMAGE_ASPECT_STENCIL_BIT: u32 = 4;

pub const SAMPLE_COUNT_1_BIT: u32 = 1;
pub const SAMPLE_COUNT_2_BIT: u32 = 2;
pub const SAMPLE_COUNT_4_BIT: u32 = 4;
pub const SAMPLE_COUNT_8_BIT: u32 = 8;

pub const SHARING_MODE_EXCLUSIVE: u32 = 0;
pub const COMPONENT_SWIZZLE_IDENTITY: u32 = 0;

// ---- buffers -------------------------------------------------------------------------------------------------------
pub const BUFFER_USAGE_TRANSFER_SRC_BIT: u32 = 1;
pub const BUFFER_USAGE_TRANSFER_DST_BIT: u32 = 2;
pub const BUFFER_USAGE_UNIFORM_BUFFER_BIT: u32 = 16;
pub const BUFFER_USAGE_STORAGE_BUFFER_BIT: u32 = 32;
pub const BUFFER_USAGE_INDEX_BUFFER_BIT: u32 = 64;
pub const BUFFER_USAGE_VERTEX_BUFFER_BIT: u32 = 128;
pub const INDEX_TYPE_UINT32: u32 = 1;

// ---- render pass ---------------------------------------------------------------------------------------------------
pub const ATTACHMENT_LOAD_OP_LOAD: u32 = 0;
pub const ATTACHMENT_LOAD_OP_CLEAR: u32 = 1;
pub const ATTACHMENT_LOAD_OP_DONT_CARE: u32 = 2;
pub const ATTACHMENT_STORE_OP_STORE: u32 = 0;
pub const ATTACHMENT_STORE_OP_DONT_CARE: u32 = 1;
pub const PIPELINE_BIND_POINT_GRAPHICS: u32 = 0;
pub const DYNAMIC_STATE_VIEWPORT: u32 = 0;
pub const DYNAMIC_STATE_SCISSOR: u32 = 1;
pub const DYNAMIC_STATE_BLEND_CONSTANTS: u32 = 4;
pub const SUBPASS_CONTENTS_INLINE: u32 = 0;

pub const PIPELINE_STAGE_TOP_OF_PIPE_BIT: u32 = 1;
pub const PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT: u32 = 1024;
pub const PIPELINE_STAGE_VERTEX_SHADER_BIT: u32 = 8;
pub const PIPELINE_STAGE_FRAGMENT_SHADER_BIT: u32 = 128;
pub const PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT: u32 = 256;
pub const PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT: u32 = 512;
pub const PIPELINE_STAGE_TRANSFER_BIT: u32 = 4096;
pub const PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT: u32 = 8192;
pub const PIPELINE_STAGE_HOST_BIT: u32 = 16384;
pub const PIPELINE_STAGE_VERTEX_INPUT_BIT: u32 = 4;
pub const PIPELINE_STAGE_COMPUTE_SHADER_BIT: u32 = 2048;

pub const ACCESS_INPUT_ATTACHMENT_READ_BIT: u32 = 16;
pub const ACCESS_SHADER_READ_BIT: u32 = 32;
pub const ACCESS_COLOR_ATTACHMENT_READ_BIT: u32 = 128;
pub const ACCESS_DEPTH_STENCIL_ATTACHMENT_READ_BIT: u32 = 512;
pub const ACCESS_COLOR_ATTACHMENT_WRITE_BIT: u32 = 256;
pub const ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT: u32 = 1024;
pub const ACCESS_TRANSFER_READ_BIT: u32 = 2048;
pub const ACCESS_TRANSFER_WRITE_BIT: u32 = 4096;
pub const ACCESS_HOST_READ_BIT: u32 = 8192;
pub const ACCESS_INDEX_READ_BIT: u32 = 2;
pub const ACCESS_VERTEX_ATTRIBUTE_READ_BIT: u32 = 4;
pub const ACCESS_SHADER_WRITE_BIT: u32 = 64;

pub const DEPENDENCY_BY_REGION_BIT: u32 = 1;

// ---- pipeline ------------------------------------------------------------------------------------------------------
pub const SHADER_STAGE_VERTEX_BIT: u32 = 1;
pub const SHADER_STAGE_FRAGMENT_BIT: u32 = 16;
pub const SHADER_STAGE_COMPUTE_BIT: u32 = 32;
pub const PIPELINE_BIND_POINT_COMPUTE: u32 = 1;
pub const VERTEX_INPUT_RATE_VERTEX: u32 = 0;
pub const VERTEX_INPUT_RATE_INSTANCE: u32 = 1;
pub const PRIMITIVE_TOPOLOGY_TRIANGLE_LIST: u32 = 3;
pub const POLYGON_MODE_FILL: u32 = 0;
pub const CULL_MODE_NONE: u32 = 0;
pub const CULL_MODE_BACK_BIT: u32 = 2;
pub const FRONT_FACE_COUNTER_CLOCKWISE: u32 = 0;
pub const FRONT_FACE_CLOCKWISE: u32 = 1;
pub const COMPARE_OP_ALWAYS: u32 = 7;
pub const COMPARE_OP_GREATER: u32 = 4;
pub const COMPARE_OP_GREATER_OR_EQUAL: u32 = 6;
pub const STENCIL_OP_KEEP: u32 = 0;
pub const BLEND_FACTOR_ZERO: u32 = 0;
pub const BLEND_FACTOR_ONE: u32 = 1;
pub const BLEND_FACTOR_SRC_COLOR: u32 = 2;
pub const BLEND_FACTOR_ONE_MINUS_SRC_ALPHA: u32 = 7;
pub const BLEND_FACTOR_CONSTANT_ALPHA: u32 = 12;
pub const BLEND_FACTOR_ONE_MINUS_CONSTANT_ALPHA: u32 = 13;
pub const BLEND_OP_ADD: u32 = 0;
pub const COLOR_COMPONENT_R_BIT: u32 = 1;
pub const COLOR_COMPONENT_G_BIT: u32 = 2;
pub const COLOR_COMPONENT_B_BIT: u32 = 4;
pub const COLOR_COMPONENT_A_BIT: u32 = 8;
pub const LOGIC_OP_COPY: u32 = 3;

// ---- samplers, descriptors -----------------------------------------------------------------------------------------
pub const SAMPLER_ADDRESS_MODE_REPEAT: u32 = 0;
pub const SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE: u32 = 2;
pub const SAMPLER_MIPMAP_MODE_NEAREST: u32 = 0;
pub const BORDER_COLOR_FLOAT_TRANSPARENT_BLACK: u32 = 0;
pub const COMPARE_OP_NEVER: u32 = 0;
pub const COMPARE_OP_LESS_OR_EQUAL: u32 = 3;
pub const DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER: u32 = 1;
pub const DESCRIPTOR_TYPE_UNIFORM_BUFFER: u32 = 6;
pub const DESCRIPTOR_TYPE_INPUT_ATTACHMENT: u32 = 10;
pub const DESCRIPTOR_TYPE_STORAGE_BUFFER: u32 = 7;

// Byte offsets of the compute limits inside VkPhysicalDeviceLimits (whose struct here names only its first ten fields); the layout
// check compares them with the header's offsetof.
pub const LIMITS_COMPUTE_WORK_GROUP_COUNT_AT: usize = 220; // no-c
pub const LIMITS_COMPUTE_WORK_GROUP_INVOCATIONS_AT: usize = 232; // no-c
pub const LIMITS_COMPUTE_WORK_GROUP_SIZE_AT: usize = 236; // no-c
pub const LIMITS_TIMESTAMP_PERIOD_AT: usize = 424; // no-c

// ---- timestamps (marks.rs) ---------------------------------------------------------------------------------------------
pub const STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO: u32 = 11;
pub const QUERY_TYPE_TIMESTAMP: u32 = 2;
pub const QUERY_RESULT_64_BIT: u32 = 1;

// ---- window system integration (VK_KHR_surface, VK_KHR_xcb_surface, VK_KHR_swapchain) -----------------------------------
pub const COLOR_SPACE_SRGB_NONLINEAR_KHR: u32 = 0;
pub const PRESENT_MODE_IMMEDIATE_KHR: u32 = 0;
pub const PRESENT_MODE_MAILBOX_KHR: u32 = 1;
pub const PRESENT_MODE_FIFO_KHR: u32 = 2;
pub const PRESENT_MODE_FIFO_RELAXED_KHR: u32 = 3;
pub const COMPOSITE_ALPHA_OPAQUE_BIT_KHR: u32 = 1;
pub const SURFACE_TRANSFORM_IDENTITY_BIT_KHR: u32 = 1;
pub const FILTER_NEAREST: u32 = 0;
pub const FILTER_LINEAR: u32 = 1;

// ---- command buffers -----------------------------------------------------------------------------------------------
pub const COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT: u32 = 2;
pub const COMMAND_BUFFER_LEVEL_PRIMARY: u32 = 0;
pub const COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT: u32 = 1;

// ---- debug utils (VK_EXT_debug_utils) ------------------------------------------------------------------------------
pub const DEBUG_UTILS_MESSAGE_SEVERITY_VERBOSE_BIT_EXT: u32 = 1;
pub const DEBUG_UTILS_MESSAGE_SEVERITY_INFO_BIT_EXT: u32 = 16;
pub const DEBUG_UTILS_MESSAGE_SEVERITY_WARNING_BIT_EXT: u32 = 256;
pub const DEBUG_UTILS_MESSAGE_SEVERITY_ERROR_BIT_EXT: u32 = 4096;
pub const DEBUG_UTILS_MESSAGE_TYPE_GENERAL_BIT_EXT: u32 = 1;
pub const DEBUG_UTILS_MESSAGE_TYPE_VALIDATION_BIT_EXT: u32 = 2;
pub const DEBUG_UTILS_MESSAGE_TYPE_PERFORMANCE_BIT_EXT: u32 = 4;

// ---- structs -------------------------------------------------------------------------------------------------------
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExtent2D {
    pub width: u32,
    pub height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExtent3D {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkOffset2D {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkOffset3D {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRect2D {
    pub offset: VkOffset2D,
    pub extent: VkExtent2D,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkViewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub min_depth: f32,
    pub max_depth: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkApplicationInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub p_application_name: *const u8,
    pub application_version: u32,
    pub p_engine_name: *const u8,
    pub engine_version: u32,
    pub api_version: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkInstanceCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub p_application_info: *const VkApplicationInfo,
    pub enabled_layer_count: u32,
    pub pp_enabled_layer_names: *const *const u8,
    pub enabled_extension_count: u32,
    pub pp_enabled_extension_names: *const *const u8,
}

// The limits are opaque here but for their first ten members (all u32); the rest is only there to get the size right.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceLimits {
    pub max_image_dimension_1d: u32,
    pub max_image_dimension_2d: u32,
    pub max_image_dimension_3d: u32,
    pub max_image_dimension_cube: u32,
    pub max_image_array_layers: u32,
    pub max_texel_buffer_elements: u32,
    pub max_uniform_buffer_range: u32,
    pub max_storage_buffer_range: u32,
    pub max_push_constants_size: u32,
    pub max_memory_allocation_count: u32,
    pub rest: [u64; 58],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceSparseProperties {
    pub residency_standard_2d_block_shape: u32,
    pub residency_standard_2d_multisample_block_shape: u32,
    pub residency_standard_3d_block_shape: u32,
    pub residency_aligned_mip_size: u32,
    pub residency_non_resident_strict: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceProperties {
    pub api_version: u32,
    pub driver_version: u32,
    pub vendor_id: u32,
    pub device_id: u32,
    pub device_type: u32,
    pub device_name: [u8; 256],
    pub pipeline_cache_uuid: [u8; 16],
    pub limits: VkPhysicalDeviceLimits,
    pub sparse_properties: VkPhysicalDeviceSparseProperties,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkQueueFamilyProperties {
    pub queue_flags: u32,
    pub queue_count: u32,
    pub timestamp_valid_bits: u32,
    pub min_image_transfer_granularity: VkExtent3D,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryType {
    pub property_flags: u32,
    pub heap_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryHeap {
    pub size: u64,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceMemoryProperties {
    pub memory_type_count: u32,
    pub memory_types: [VkMemoryType; 32],
    pub memory_heap_count: u32,
    pub memory_heaps: [VkMemoryHeap; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkFormatProperties {
    pub linear_tiling_features: u32,
    pub optimal_tiling_features: u32,
    pub buffer_features: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageFormatProperties {
    pub max_extent: VkExtent3D,
    pub max_mip_levels: u32,
    pub max_array_layers: u32,
    pub sample_counts: u32,
    pub max_resource_size: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDeviceQueueCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub queue_family_index: u32,
    pub queue_count: u32,
    pub p_queue_priorities: *const f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDeviceCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub queue_create_info_count: u32,
    pub p_queue_create_infos: *const VkDeviceQueueCreateInfo,
    pub enabled_layer_count: u32,
    pub pp_enabled_layer_names: *const *const u8,
    pub enabled_extension_count: u32,
    pub pp_enabled_extension_names: *const *const u8,
    pub p_enabled_features: *const u8, // VkPhysicalDeviceFeatures, always null here (no optional feature is used)
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryRequirements {
    pub size: u64,
    pub alignment: u64,
    pub memory_type_bits: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryAllocateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub allocation_size: u64,
    pub memory_type_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub size: u64,
    pub usage: u32,
    pub sharing_mode: u32,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub image_type: u32,
    pub format: u32,
    pub extent: VkExtent3D,
    pub mip_levels: u32,
    pub array_layers: u32,
    pub samples: u32,
    pub tiling: u32,
    pub usage: u32,
    pub sharing_mode: u32,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
    pub initial_layout: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkComponentMapping {
    pub r: u32,
    pub g: u32,
    pub b: u32,
    pub a: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageSubresourceRange {
    pub aspect_mask: u32,
    pub base_mip_level: u32,
    pub level_count: u32,
    pub base_array_layer: u32,
    pub layer_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageSubresourceLayers {
    pub aspect_mask: u32,
    pub mip_level: u32,
    pub base_array_layer: u32,
    pub layer_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageViewCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub image: u64,
    pub view_type: u32,
    pub format: u32,
    pub components: VkComponentMapping,
    pub subresource_range: VkImageSubresourceRange,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferImageCopy {
    pub buffer_offset: u64,
    pub buffer_row_length: u32,
    pub buffer_image_height: u32,
    pub image_subresource: VkImageSubresourceLayers,
    pub image_offset: VkOffset3D,
    pub image_extent: VkExtent3D,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferCopy {
    pub src_offset: u64,
    pub dst_offset: u64,
    pub size: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferMemoryBarrier {
    pub s_type: u32,
    pub p_next: *const u8,
    pub src_access_mask: u32,
    pub dst_access_mask: u32,
    pub src_queue_family_index: u32,
    pub dst_queue_family_index: u32,
    pub buffer: u64,
    pub offset: u64,
    pub size: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAttachmentDescription {
    pub flags: u32,
    pub format: u32,
    pub samples: u32,
    pub load_op: u32,
    pub store_op: u32,
    pub stencil_load_op: u32,
    pub stencil_store_op: u32,
    pub initial_layout: u32,
    pub final_layout: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAttachmentReference {
    pub attachment: u32,
    pub layout: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubpassDescription {
    pub flags: u32,
    pub pipeline_bind_point: u32,
    pub input_attachment_count: u32,
    pub p_input_attachments: *const VkAttachmentReference,
    pub color_attachment_count: u32,
    pub p_color_attachments: *const VkAttachmentReference,
    pub p_resolve_attachments: *const VkAttachmentReference,
    pub p_depth_stencil_attachment: *const VkAttachmentReference,
    pub preserve_attachment_count: u32,
    pub p_preserve_attachments: *const u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubpassDependency {
    pub src_subpass: u32,
    pub dst_subpass: u32,
    pub src_stage_mask: u32,
    pub dst_stage_mask: u32,
    pub src_access_mask: u32,
    pub dst_access_mask: u32,
    pub dependency_flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRenderPassCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub attachment_count: u32,
    pub p_attachments: *const VkAttachmentDescription,
    pub subpass_count: u32,
    pub p_subpasses: *const VkSubpassDescription,
    pub dependency_count: u32,
    pub p_dependencies: *const VkSubpassDependency,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkFramebufferCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub render_pass: u64,
    pub attachment_count: u32,
    pub p_attachments: *const u64,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
}

// A union in C (four floats, four ints or a depth and a stencil); the floats are all that is needed: a depth goes in v[0].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkClearValue {
    pub v: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkClearAttachment {
    pub aspect_mask: u32,
    pub color_attachment: u32,
    pub clear_value: VkClearValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkClearRect {
    pub rect: VkRect2D,
    pub base_array_layer: u32,
    pub layer_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRenderPassBeginInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub render_pass: u64,
    pub framebuffer: u64,
    pub render_area: VkRect2D,
    pub clear_value_count: u32,
    pub p_clear_values: *const VkClearValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkShaderModuleCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub code_size: usize,
    pub p_code: *const u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPushConstantRange {
    pub stage_flags: u32,
    pub offset: u32,
    pub size: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineLayoutCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub set_layout_count: u32,
    pub p_set_layouts: *const u64,
    pub push_constant_range_count: u32,
    pub p_push_constant_ranges: *const VkPushConstantRange,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineShaderStageCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub stage: u32,
    pub module: u64,
    pub p_name: *const u8,
    pub p_specialization_info: *const u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVertexInputBindingDescription {
    pub binding: u32,
    pub stride: u32,
    pub input_rate: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkVertexInputAttributeDescription {
    pub location: u32,
    pub binding: u32,
    pub format: u32,
    pub offset: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineVertexInputStateCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub vertex_binding_description_count: u32,
    pub p_vertex_binding_descriptions: *const VkVertexInputBindingDescription,
    pub vertex_attribute_description_count: u32,
    pub p_vertex_attribute_descriptions: *const VkVertexInputAttributeDescription,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineInputAssemblyStateCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub topology: u32,
    pub primitive_restart_enable: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineViewportStateCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub viewport_count: u32,
    pub p_viewports: *const VkViewport,
    pub scissor_count: u32,
    pub p_scissors: *const VkRect2D,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineRasterizationStateCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub depth_clamp_enable: u32,
    pub rasterizer_discard_enable: u32,
    pub polygon_mode: u32,
    pub cull_mode: u32,
    pub front_face: u32,
    pub depth_bias_enable: u32,
    pub depth_bias_constant_factor: f32,
    pub depth_bias_clamp: f32,
    pub depth_bias_slope_factor: f32,
    pub line_width: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineMultisampleStateCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub rasterization_samples: u32,
    pub sample_shading_enable: u32,
    pub min_sample_shading: f32,
    pub p_sample_mask: *const u32,
    pub alpha_to_coverage_enable: u32,
    pub alpha_to_one_enable: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkStencilOpState {
    pub fail_op: u32,
    pub pass_op: u32,
    pub depth_fail_op: u32,
    pub compare_op: u32,
    pub compare_mask: u32,
    pub write_mask: u32,
    pub reference: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineDepthStencilStateCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub depth_test_enable: u32,
    pub depth_write_enable: u32,
    pub depth_compare_op: u32,
    pub depth_bounds_test_enable: u32,
    pub stencil_test_enable: u32,
    pub front: VkStencilOpState,
    pub back: VkStencilOpState,
    pub min_depth_bounds: f32,
    pub max_depth_bounds: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineColorBlendAttachmentState {
    pub blend_enable: u32,
    pub src_color_blend_factor: u32,
    pub dst_color_blend_factor: u32,
    pub color_blend_op: u32,
    pub src_alpha_blend_factor: u32,
    pub dst_alpha_blend_factor: u32,
    pub alpha_blend_op: u32,
    pub color_write_mask: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineColorBlendStateCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub logic_op_enable: u32,
    pub logic_op: u32,
    pub attachment_count: u32,
    pub p_attachments: *const VkPipelineColorBlendAttachmentState,
    pub blend_constants: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineDynamicStateCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub dynamic_state_count: u32,
    pub p_dynamic_states: *const u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkGraphicsPipelineCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub stage_count: u32,
    pub p_stages: *const VkPipelineShaderStageCreateInfo,
    pub p_vertex_input_state: *const VkPipelineVertexInputStateCreateInfo,
    pub p_input_assembly_state: *const VkPipelineInputAssemblyStateCreateInfo,
    pub p_tessellation_state: *const u8,
    pub p_viewport_state: *const VkPipelineViewportStateCreateInfo,
    pub p_rasterization_state: *const VkPipelineRasterizationStateCreateInfo,
    pub p_multisample_state: *const VkPipelineMultisampleStateCreateInfo,
    pub p_depth_stencil_state: *const VkPipelineDepthStencilStateCreateInfo,
    pub p_color_blend_state: *const VkPipelineColorBlendStateCreateInfo,
    pub p_dynamic_state: *const u8,
    pub layout: u64,
    pub render_pass: u64,
    pub subpass: u32,
    pub base_pipeline_handle: u64,
    pub base_pipeline_index: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCommandPoolCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub queue_family_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCommandBufferAllocateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub command_pool: u64,
    pub level: u32,
    pub command_buffer_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkCommandBufferBeginInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub p_inheritance_info: *const u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSubmitInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub wait_semaphore_count: u32,
    pub p_wait_semaphores: *const u64,
    pub p_wait_dst_stage_mask: *const u32,
    pub command_buffer_count: u32,
    pub p_command_buffers: *const usize,
    pub signal_semaphore_count: u32,
    pub p_signal_semaphores: *const u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkFenceCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageMemoryBarrier {
    pub s_type: u32,
    pub p_next: *const u8,
    pub src_access_mask: u32,
    pub dst_access_mask: u32,
    pub old_layout: u32,
    pub new_layout: u32,
    pub src_queue_family_index: u32,
    pub dst_queue_family_index: u32,
    pub image: u64,
    pub subresource_range: VkImageSubresourceRange,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSamplerCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub mag_filter: u32,
    pub min_filter: u32,
    pub mipmap_mode: u32,
    pub address_mode_u: u32,
    pub address_mode_v: u32,
    pub address_mode_w: u32,
    pub mip_lod_bias: f32,
    pub anisotropy_enable: u32,
    pub max_anisotropy: f32,
    pub compare_enable: u32,
    pub compare_op: u32,
    pub min_lod: f32,
    pub max_lod: f32,
    pub border_color: u32,
    pub unnormalized_coordinates: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorSetLayoutBinding {
    pub binding: u32,
    pub descriptor_type: u32,
    pub descriptor_count: u32,
    pub stage_flags: u32,
    pub p_immutable_samplers: *const u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorSetLayoutCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub binding_count: u32,
    pub p_bindings: *const VkDescriptorSetLayoutBinding,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorPoolSize {
    pub type_: u32,
    pub descriptor_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorPoolCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub max_sets: u32,
    pub pool_size_count: u32,
    pub p_pool_sizes: *const VkDescriptorPoolSize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorSetAllocateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub descriptor_pool: u64,
    pub descriptor_set_count: u32,
    pub p_set_layouts: *const u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorImageInfo {
    pub sampler: u64,
    pub image_view: u64,
    pub image_layout: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDescriptorBufferInfo {
    pub buffer: u64,
    pub offset: u64,
    pub range: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkWriteDescriptorSet {
    pub s_type: u32,
    pub p_next: *const u8,
    pub dst_set: u64,
    pub dst_binding: u32,
    pub dst_array_element: u32,
    pub descriptor_count: u32,
    pub descriptor_type: u32,
    pub p_image_info: *const VkDescriptorImageInfo,
    pub p_buffer_info: *const VkDescriptorBufferInfo,
    pub p_texel_buffer_view: *const u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageBlit {
    pub src_subresource: VkImageSubresourceLayers,
    pub src_offsets: [VkOffset3D; 2],
    pub dst_subresource: VkImageSubresourceLayers,
    pub dst_offsets: [VkOffset3D; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSemaphoreCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkXcbSurfaceCreateInfoKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub connection: usize, // xcb_connection_t *
    pub window: u32,       // xcb_window_t
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSurfaceFormatKHR {
    pub format: u32,
    pub color_space: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSurfaceCapabilitiesKHR {
    pub min_image_count: u32,
    pub max_image_count: u32,
    pub current_extent: VkExtent2D,
    pub min_image_extent: VkExtent2D,
    pub max_image_extent: VkExtent2D,
    pub max_image_array_layers: u32,
    pub supported_transforms: u32,
    pub current_transform: u32,
    pub supported_composite_alpha: u32,
    pub supported_usage_flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkSwapchainCreateInfoKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub surface: u64,
    pub min_image_count: u32,
    pub image_format: u32,
    pub image_color_space: u32,
    pub image_extent: VkExtent2D,
    pub image_array_layers: u32,
    pub image_usage: u32,
    pub image_sharing_mode: u32,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
    pub pre_transform: u32,
    pub composite_alpha: u32,
    pub present_mode: u32,
    pub clipped: u32,
    pub old_swapchain: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPresentInfoKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub wait_semaphore_count: u32,
    pub p_wait_semaphores: *const u64,
    pub swapchain_count: u32,
    pub p_swapchains: *const u64,
    pub p_image_indices: *const u32,
    pub p_results: *mut i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDebugUtilsMessengerCallbackDataEXT {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub p_message_id_name: *const u8,
    pub message_id_number: i32,
    pub p_message: *const u8,
    pub queue_label_count: u32,
    pub p_queue_labels: *const u8,
    pub cmd_buf_label_count: u32,
    pub p_cmd_buf_labels: *const u8,
    pub object_count: u32,
    pub p_objects: *const u8,
}

pub type DebugCallback = extern "C" fn(u32, u32, *const VkDebugUtilsMessengerCallbackDataEXT, *mut u8) -> u32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkDebugUtilsMessengerCreateInfoEXT {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub message_severity: u32,
    pub message_type: u32,
    pub pfn_user_callback: DebugCallback,
    pub p_user_data: *mut u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPipelineCacheCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub initial_data_size: usize,
    pub p_initial_data: *const u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkComputePipelineCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub stage: VkPipelineShaderStageCreateInfo,
    pub layout: u64,
    pub base_pipeline_handle: u64,
    pub base_pipeline_index: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryBarrier {
    pub s_type: u32,
    pub p_next: *const u8,
    pub src_access_mask: u32,
    pub dst_access_mask: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkQueryPoolCreateInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub query_type: u32,
    pub query_count: u32,
    pub pipeline_statistics: u32,
}

// ---- functions -----------------------------------------------------------------------------------------------------
// Every one of these is called through the loader (libvulkan.so.1); the allocator argument is always null.
unsafe extern "C" {
    // libc's, for reading mapped GPU memory in wide blocks
    pub fn memcpy(dst: *mut std::ffi::c_void, src: *const std::ffi::c_void, n: usize) -> *mut std::ffi::c_void;
    pub fn vkCreateInstance(info: *const VkInstanceCreateInfo, alloc: *const u8, instance: *mut VkInstance) -> i32;
    pub fn vkDestroyInstance(instance: VkInstance, alloc: *const u8);
    pub fn vkEnumeratePhysicalDevices(instance: VkInstance, count: *mut u32, devices: *mut VkPhysicalDevice) -> i32;
    pub fn vkGetPhysicalDeviceProperties(device: VkPhysicalDevice, props: *mut VkPhysicalDeviceProperties);
    pub fn vkGetPhysicalDeviceQueueFamilyProperties(device: VkPhysicalDevice, count: *mut u32, props: *mut VkQueueFamilyProperties);
    pub fn vkGetPhysicalDeviceMemoryProperties(device: VkPhysicalDevice, props: *mut VkPhysicalDeviceMemoryProperties);
    pub fn vkGetPhysicalDeviceFormatProperties(device: VkPhysicalDevice, format: u32, props: *mut VkFormatProperties);
    pub fn vkGetPhysicalDeviceImageFormatProperties(device: VkPhysicalDevice, format: u32, image_type: u32, tiling: u32, usage: u32, flags: u32, props: *mut VkImageFormatProperties) -> i32;
    pub fn vkCreateDevice(device: VkPhysicalDevice, info: *const VkDeviceCreateInfo, alloc: *const u8, out: *mut VkDevice) -> i32;
    pub fn vkDestroyDevice(device: VkDevice, alloc: *const u8);
    pub fn vkGetDeviceQueue(device: VkDevice, family: u32, index: u32, queue: *mut VkQueue);
    pub fn vkDeviceWaitIdle(device: VkDevice) -> i32;

    pub fn vkAllocateMemory(device: VkDevice, info: *const VkMemoryAllocateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkFreeMemory(device: VkDevice, memory: u64, alloc: *const u8);
    pub fn vkMapMemory(device: VkDevice, memory: u64, offset: u64, size: u64, flags: u32, data: *mut *mut u8) -> i32;
    pub fn vkUnmapMemory(device: VkDevice, memory: u64);

    pub fn vkCreateBuffer(device: VkDevice, info: *const VkBufferCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyBuffer(device: VkDevice, buffer: u64, alloc: *const u8);
    pub fn vkGetBufferMemoryRequirements(device: VkDevice, buffer: u64, req: *mut VkMemoryRequirements);
    pub fn vkBindBufferMemory(device: VkDevice, buffer: u64, memory: u64, offset: u64) -> i32;

    pub fn vkCreateImage(device: VkDevice, info: *const VkImageCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyImage(device: VkDevice, image: u64, alloc: *const u8);
    pub fn vkGetImageMemoryRequirements(device: VkDevice, image: u64, req: *mut VkMemoryRequirements);
    pub fn vkBindImageMemory(device: VkDevice, image: u64, memory: u64, offset: u64) -> i32;
    pub fn vkCreateImageView(device: VkDevice, info: *const VkImageViewCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyImageView(device: VkDevice, view: u64, alloc: *const u8);

    pub fn vkCreateRenderPass(device: VkDevice, info: *const VkRenderPassCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyRenderPass(device: VkDevice, pass: u64, alloc: *const u8);
    pub fn vkCreateFramebuffer(device: VkDevice, info: *const VkFramebufferCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyFramebuffer(device: VkDevice, fb: u64, alloc: *const u8);

    pub fn vkCreateShaderModule(device: VkDevice, info: *const VkShaderModuleCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyShaderModule(device: VkDevice, module: u64, alloc: *const u8);
    pub fn vkCreatePipelineLayout(device: VkDevice, info: *const VkPipelineLayoutCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyPipelineLayout(device: VkDevice, layout: u64, alloc: *const u8);
    pub fn vkCreatePipelineCache(device: VkDevice, info: *const VkPipelineCacheCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyPipelineCache(device: VkDevice, cache: u64, alloc: *const u8);
    pub fn vkGetPipelineCacheData(device: VkDevice, cache: u64, size: *mut usize, data: *mut u8) -> i32;
    pub fn vkCreateGraphicsPipelines(device: VkDevice, cache: u64, count: u32, infos: *const VkGraphicsPipelineCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyPipeline(device: VkDevice, pipeline: u64, alloc: *const u8);
    pub fn vkCreateComputePipelines(device: VkDevice, cache: u64, count: u32, infos: *const VkComputePipelineCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkCmdDispatch(cmd: VkCommandBuffer, x: u32, y: u32, z: u32);

    pub fn vkCreateSampler(device: VkDevice, info: *const VkSamplerCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroySampler(device: VkDevice, sampler: u64, alloc: *const u8);
    pub fn vkCreateDescriptorSetLayout(device: VkDevice, info: *const VkDescriptorSetLayoutCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyDescriptorSetLayout(device: VkDevice, layout: u64, alloc: *const u8);
    pub fn vkCreateDescriptorPool(device: VkDevice, info: *const VkDescriptorPoolCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyDescriptorPool(device: VkDevice, pool: u64, alloc: *const u8);
    pub fn vkAllocateDescriptorSets(device: VkDevice, info: *const VkDescriptorSetAllocateInfo, out: *mut u64) -> i32;
    // the copies argument (VkCopyDescriptorSet) is never used: always 0 copies and a null pointer
    pub fn vkUpdateDescriptorSets(device: VkDevice, write_count: u32, writes: *const VkWriteDescriptorSet, copy_count: u32, copies: *const u8);
    pub fn vkCmdBindDescriptorSets(cmd: VkCommandBuffer, bind_point: u32, layout: u64, first_set: u32, count: u32, sets: *const u64, dynamic_count: u32, dynamic_offsets: *const u32);
    pub fn vkCmdCopyBufferToImage(cmd: VkCommandBuffer, src: u64, dst: u64, layout: u32, count: u32, regions: *const VkBufferImageCopy);

    pub fn vkCreateCommandPool(device: VkDevice, info: *const VkCommandPoolCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyCommandPool(device: VkDevice, pool: u64, alloc: *const u8);
    pub fn vkAllocateCommandBuffers(device: VkDevice, info: *const VkCommandBufferAllocateInfo, out: *mut VkCommandBuffer) -> i32;
    pub fn vkFreeCommandBuffers(device: VkDevice, pool: u64, count: u32, buffers: *const VkCommandBuffer);
    pub fn vkBeginCommandBuffer(cmd: VkCommandBuffer, info: *const VkCommandBufferBeginInfo) -> i32;
    pub fn vkEndCommandBuffer(cmd: VkCommandBuffer) -> i32;
    pub fn vkResetCommandBuffer(cmd: VkCommandBuffer, flags: u32) -> i32;

    pub fn vkCreateFence(device: VkDevice, info: *const VkFenceCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyFence(device: VkDevice, fence: u64, alloc: *const u8);
    pub fn vkResetFences(device: VkDevice, count: u32, fences: *const u64) -> i32;
    pub fn vkWaitForFences(device: VkDevice, count: u32, fences: *const u64, wait_all: u32, timeout: u64) -> i32;
    pub fn vkQueueSubmit(queue: VkQueue, count: u32, submits: *const VkSubmitInfo, fence: u64) -> i32;

    pub fn vkCmdBeginRenderPass(cmd: VkCommandBuffer, info: *const VkRenderPassBeginInfo, contents: u32);
    pub fn vkCmdNextSubpass(cmd: VkCommandBuffer, contents: u32);
    pub fn vkCmdEndRenderPass(cmd: VkCommandBuffer);
    pub fn vkCmdBindPipeline(cmd: VkCommandBuffer, bind_point: u32, pipeline: u64);
    pub fn vkCmdSetViewport(cmd: VkCommandBuffer, first: u32, count: u32, viewports: *const VkViewport);
    pub fn vkCmdSetScissor(cmd: VkCommandBuffer, first: u32, count: u32, scissors: *const VkRect2D);
    pub fn vkCmdSetBlendConstants(cmd: VkCommandBuffer, constants: *const f32);
    pub fn vkCmdBindVertexBuffers(cmd: VkCommandBuffer, first: u32, count: u32, buffers: *const u64, offsets: *const u64);
    pub fn vkCmdPushConstants(cmd: VkCommandBuffer, layout: u64, stages: u32, offset: u32, size: u32, data: *const u8);
    pub fn vkCmdBindIndexBuffer(cmd: VkCommandBuffer, buffer: u64, offset: u64, index_type: u32);
    pub fn vkCmdDraw(cmd: VkCommandBuffer, vertex_count: u32, instance_count: u32, first_vertex: u32, first_instance: u32);
    pub fn vkCmdDrawIndexed(cmd: VkCommandBuffer, index_count: u32, instance_count: u32, first_index: u32, vertex_offset: i32, first_instance: u32);
    pub fn vkCmdCopyBuffer(cmd: VkCommandBuffer, src: u64, dst: u64, count: u32, regions: *const VkBufferCopy);
    pub fn vkCmdCopyImageToBuffer(cmd: VkCommandBuffer, image: u64, layout: u32, buffer: u64, count: u32, regions: *const VkBufferImageCopy);
    pub fn vkCmdPipelineBarrier(
        cmd: VkCommandBuffer,
        src_stage: u32,
        dst_stage: u32,
        dependency_flags: u32,
        memory_barrier_count: u32,
        memory_barriers: *const u8,
        buffer_barrier_count: u32,
        buffer_barriers: *const VkBufferMemoryBarrier,
        image_barrier_count: u32,
        image_barriers: *const VkImageMemoryBarrier,
    );

    pub fn vkCreateQueryPool(device: VkDevice, info: *const VkQueryPoolCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroyQueryPool(device: VkDevice, pool: u64, alloc: *const u8);
    pub fn vkGetQueryPoolResults(device: VkDevice, pool: u64, first: u32, count: u32, bytes: usize, out: *mut u64, stride: u64, flags: u32) -> i32;
    pub fn vkCmdResetQueryPool(cmd: VkCommandBuffer, pool: u64, first: u32, count: u32);
    pub fn vkCmdWriteTimestamp(cmd: VkCommandBuffer, stage: u32, pool: u64, query: u32);

    pub fn vkCreateSemaphore(device: VkDevice, info: *const VkSemaphoreCreateInfo, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroySemaphore(device: VkDevice, semaphore: u64, alloc: *const u8);
    pub fn vkCmdBlitImage(cmd: VkCommandBuffer, src: u64, src_layout: u32, dst: u64, dst_layout: u32, count: u32, regions: *const VkImageBlit, filter: u32);
    // the colour is a VkClearColorValue (a union of four floats, ints or uints) in C; four floats are all that is used
    pub fn vkCmdClearColorImage(cmd: VkCommandBuffer, image: u64, layout: u32, color: *const VkClearValue, range_count: u32, ranges: *const VkImageSubresourceRange);
    pub fn vkCmdClearAttachments(cmd: VkCommandBuffer, attachment_count: u32, attachments: *const VkClearAttachment, rect_count: u32, rects: *const VkClearRect);

    // window system integration; the loader exports these (VK_KHR_surface and VK_KHR_xcb_surface are instance extensions,
    // VK_KHR_swapchain a device one)
    pub fn vkCreateXcbSurfaceKHR(instance: VkInstance, info: *const VkXcbSurfaceCreateInfoKHR, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroySurfaceKHR(instance: VkInstance, surface: u64, alloc: *const u8);
    pub fn vkGetPhysicalDeviceSurfaceSupportKHR(device: VkPhysicalDevice, family: u32, surface: u64, supported: *mut u32) -> i32;
    pub fn vkGetPhysicalDeviceSurfaceCapabilitiesKHR(device: VkPhysicalDevice, surface: u64, caps: *mut VkSurfaceCapabilitiesKHR) -> i32;
    pub fn vkGetPhysicalDeviceSurfaceFormatsKHR(device: VkPhysicalDevice, surface: u64, count: *mut u32, formats: *mut VkSurfaceFormatKHR) -> i32;
    pub fn vkGetPhysicalDeviceSurfacePresentModesKHR(device: VkPhysicalDevice, surface: u64, count: *mut u32, modes: *mut u32) -> i32;
    pub fn vkCreateSwapchainKHR(device: VkDevice, info: *const VkSwapchainCreateInfoKHR, alloc: *const u8, out: *mut u64) -> i32;
    pub fn vkDestroySwapchainKHR(device: VkDevice, swapchain: u64, alloc: *const u8);
    pub fn vkGetSwapchainImagesKHR(device: VkDevice, swapchain: u64, count: *mut u32, images: *mut u64) -> i32;
    pub fn vkAcquireNextImageKHR(device: VkDevice, swapchain: u64, timeout: u64, semaphore: u64, fence: u64, index: *mut u32) -> i32;
    pub fn vkQueuePresentKHR(queue: VkQueue, info: *const VkPresentInfoKHR) -> i32;

    // The loader does not export the functions of VK_EXT_debug_utils, so they are fetched by name (see DebugFns in gpu.rs).
    pub fn vkGetInstanceProcAddr(instance: VkInstance, name: *const u8) -> usize;
}

// The name of a VkResult, for messages.
pub fn result_name(r: i32) -> &'static str {
    match r {
        SUCCESS => "VK_SUCCESS",
        NOT_READY => "VK_NOT_READY",
        TIMEOUT => "VK_TIMEOUT",
        INCOMPLETE => "VK_INCOMPLETE",
        ERROR_OUT_OF_HOST_MEMORY => "VK_ERROR_OUT_OF_HOST_MEMORY",
        ERROR_OUT_OF_DEVICE_MEMORY => "VK_ERROR_OUT_OF_DEVICE_MEMORY",
        ERROR_INITIALIZATION_FAILED => "VK_ERROR_INITIALIZATION_FAILED",
        ERROR_DEVICE_LOST => "VK_ERROR_DEVICE_LOST",
        ERROR_MEMORY_MAP_FAILED => "VK_ERROR_MEMORY_MAP_FAILED",
        ERROR_LAYER_NOT_PRESENT => "VK_ERROR_LAYER_NOT_PRESENT",
        ERROR_EXTENSION_NOT_PRESENT => "VK_ERROR_EXTENSION_NOT_PRESENT",
        ERROR_FEATURE_NOT_PRESENT => "VK_ERROR_FEATURE_NOT_PRESENT",
        ERROR_INCOMPATIBLE_DRIVER => "VK_ERROR_INCOMPATIBLE_DRIVER",
        ERROR_TOO_MANY_OBJECTS => "VK_ERROR_TOO_MANY_OBJECTS",
        ERROR_FORMAT_NOT_SUPPORTED => "VK_ERROR_FORMAT_NOT_SUPPORTED",
        ERROR_FRAGMENTED_POOL => "VK_ERROR_FRAGMENTED_POOL",
        SUBOPTIMAL_KHR => "VK_SUBOPTIMAL_KHR",
        ERROR_SURFACE_LOST_KHR => "VK_ERROR_SURFACE_LOST_KHR",
        ERROR_OUT_OF_DATE_KHR => "VK_ERROR_OUT_OF_DATE_KHR",
        _ => "an unknown VkResult",
    }
}
