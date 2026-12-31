// fangray::sys - the part of Vulkan 1.2, VK_KHR_acceleration_structure and VK_KHR_ray_query that fangray uses, beside the Vulkan 1.0
// of fangvk::sys. Written from the headers (vulkan_core.h 275); tools/check-ray-layout.sh compares every size, offset and constant.
#![allow(non_snake_case, non_camel_case_types)]
use fangvk::sys::*;

pub const API_VERSION_1_2: u32 = 4202496;
pub const STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES: u32 = 51;
pub const STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2: u32 = 1000059000;
pub const STRUCTURE_TYPE_PHYSICAL_DEVICE_ACCELERATION_STRUCTURE_FEATURES_KHR: u32 = 1000150013;
pub const STRUCTURE_TYPE_PHYSICAL_DEVICE_RAY_QUERY_FEATURES_KHR: u32 = 1000348013;
pub const STRUCTURE_TYPE_MEMORY_ALLOCATE_FLAGS_INFO: u32 = 1000060000;
pub const STRUCTURE_TYPE_BUFFER_DEVICE_ADDRESS_INFO: u32 = 1000244001;
pub const STRUCTURE_TYPE_ACCELERATION_STRUCTURE_BUILD_GEOMETRY_INFO_KHR: u32 = 1000150000;
pub const STRUCTURE_TYPE_ACCELERATION_STRUCTURE_DEVICE_ADDRESS_INFO_KHR: u32 = 1000150002;
pub const STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_INSTANCES_DATA_KHR: u32 = 1000150004;
pub const STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_TRIANGLES_DATA_KHR: u32 = 1000150005;
pub const STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_KHR: u32 = 1000150006;
pub const STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET_ACCELERATION_STRUCTURE_KHR: u32 = 1000150007;
pub const STRUCTURE_TYPE_ACCELERATION_STRUCTURE_CREATE_INFO_KHR: u32 = 1000150017;
pub const STRUCTURE_TYPE_ACCELERATION_STRUCTURE_BUILD_SIZES_INFO_KHR: u32 = 1000150020;
pub const MEMORY_ALLOCATE_DEVICE_ADDRESS_BIT: u32 = 2;
pub const BUFFER_USAGE_SHADER_DEVICE_ADDRESS_BIT: u32 = 0x20000;
pub const BUFFER_USAGE_ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_BIT_KHR: u32 = 0x80000;
pub const BUFFER_USAGE_ACCELERATION_STRUCTURE_STORAGE_BIT_KHR: u32 = 0x100000;
pub const PIPELINE_STAGE_ACCELERATION_STRUCTURE_BUILD_BIT_KHR: u32 = 0x2000000;
pub const ACCESS_ACCELERATION_STRUCTURE_READ_BIT_KHR: u32 = 0x200000;
pub const ACCESS_ACCELERATION_STRUCTURE_WRITE_BIT_KHR: u32 = 0x400000;
pub const DESCRIPTOR_TYPE_ACCELERATION_STRUCTURE_KHR: u32 = 1000150000;
pub const DESCRIPTOR_TYPE_STORAGE_IMAGE: u32 = 3;
pub const ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL_KHR: u32 = 0;
pub const ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL_KHR: u32 = 1;
pub const ACCELERATION_STRUCTURE_BUILD_TYPE_DEVICE_KHR: u32 = 1;
pub const BUILD_ACCELERATION_STRUCTURE_PREFER_FAST_TRACE_BIT_KHR: u32 = 4;
pub const GEOMETRY_TYPE_TRIANGLES_KHR: u32 = 0;
pub const GEOMETRY_TYPE_INSTANCES_KHR: u32 = 2;
pub const GEOMETRY_OPAQUE_BIT_KHR: u32 = 1;
pub const GEOMETRY_INSTANCE_TRIANGLE_FACING_CULL_DISABLE_BIT_KHR: u32 = 1;
pub const IMAGE_USAGE_STORAGE_BIT: u32 = 8;
pub const IMAGE_LAYOUT_GENERAL: u32 = 1;
pub const SAMPLER_MIPMAP_MODE_LINEAR: u32 = 1;
pub const FORMAT_BC5_UNORM_BLOCK: u32 = 141;
pub const FORMAT_BC7_UNORM_BLOCK: u32 = 145;
pub const FORMAT_BC7_SRGB_BLOCK: u32 = 146;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceFeatures2 {
    pub s_type: u32,
    pub p_next: *mut u8,
    pub features: [u32; 55],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceVulkan12Features {
    pub s_type: u32,
    pub p_next: *mut u8,
    pub features: [u32; 47],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceAccelerationStructureFeaturesKHR {
    pub s_type: u32,
    pub p_next: *mut u8,
    pub features: [u32; 5],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkPhysicalDeviceRayQueryFeaturesKHR {
    pub s_type: u32,
    pub p_next: *mut u8,
    pub ray_query: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkMemoryAllocateFlagsInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub flags: u32,
    pub device_mask: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkBufferDeviceAddressInfo {
    pub s_type: u32,
    pub p_next: *const u8,
    pub buffer: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAccelerationStructureGeometryTrianglesDataKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub vertex_format: u32,
    pub vertex_data: u64,
    pub vertex_stride: u64,
    pub max_vertex: u32,
    pub index_type: u32,
    pub index_data: u64,
    pub transform_data: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAccelerationStructureGeometryInstancesDataKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub array_of_pointers: u32,
    pub data: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union VkAccelerationStructureGeometryDataKHR {
    pub triangles: VkAccelerationStructureGeometryTrianglesDataKHR,
    pub instances: VkAccelerationStructureGeometryInstancesDataKHR,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAccelerationStructureGeometryKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub geometry_type: u32,
    pub geometry: VkAccelerationStructureGeometryDataKHR,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAccelerationStructureBuildGeometryInfoKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub type_: u32,
    pub flags: u32,
    pub mode: u32,
    pub src: u64,
    pub dst: u64,
    pub geometry_count: u32,
    pub p_geometries: *const VkAccelerationStructureGeometryKHR,
    pub pp_geometries: *const u8,
    pub scratch_data: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAccelerationStructureBuildRangeInfoKHR {
    pub primitive_count: u32,
    pub primitive_offset: u32,
    pub first_vertex: u32,
    pub transform_offset: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAccelerationStructureBuildSizesInfoKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub acceleration_structure_size: u64,
    pub update_scratch_size: u64,
    pub build_scratch_size: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAccelerationStructureCreateInfoKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub create_flags: u32,
    pub buffer: u64,
    pub offset: u64,
    pub size: u64,
    pub type_: u32,
    pub device_address: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAccelerationStructureDeviceAddressInfoKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub acceleration_structure: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkWriteDescriptorSetAccelerationStructureKHR {
    pub s_type: u32,
    pub p_next: *const u8,
    pub acceleration_structure_count: u32,
    pub p_acceleration_structures: *const u64,
}

// The two bit fields of C are words here: custom index in the low 24 bits and the mask above it; 24 bits of table offset, then the flags.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkAccelerationStructureInstanceKHR {
    pub transform: [f32; 12],
    pub index_and_mask: u32,
    pub offset_and_flags: u32,
    pub acceleration_structure_reference: u64,
}

pub type GetFeatures2 = unsafe extern "system" fn(VkPhysicalDevice, *mut VkPhysicalDeviceFeatures2);
pub type GetBufferAddress = unsafe extern "system" fn(VkDevice, *const VkBufferDeviceAddressInfo) -> u64;
pub type CreateAs = unsafe extern "system" fn(VkDevice, *const VkAccelerationStructureCreateInfoKHR, *const u8, *mut u64) -> i32;
pub type DestroyAs = unsafe extern "system" fn(VkDevice, u64, *const u8);
pub type GetAsSizes = unsafe extern "system" fn(VkDevice, u32, *const VkAccelerationStructureBuildGeometryInfoKHR, *const u32, *mut VkAccelerationStructureBuildSizesInfoKHR);
pub type GetAsAddress = unsafe extern "system" fn(VkDevice, *const VkAccelerationStructureDeviceAddressInfoKHR) -> u64;
pub type CmdBuildAs = unsafe extern "system" fn(VkCommandBuffer, u32, *const VkAccelerationStructureBuildGeometryInfoKHR, *const *const VkAccelerationStructureBuildRangeInfoKHR);
