#version 450
// Scenery and characters: one vertex format (position, normal, colour), lit and fogged per fragment in world.frag.
// The view-projection matrix is the one fang::math builds (OpenGL clip space: y up, depth -w..w, right handed); the lines
// below turn it into Vulkan's (y down, depth 0..w) with a reversed depth range, so that near is 1 and far is 0 and a float
// depth buffer keeps its precision to the far plane.
layout(location = 0) in vec3 in_pos;
#ifdef LOOK
layout(location = 1) in vec4 in_normal4; // the fourth: the material
#define in_normal in_normal4.xyz
#define FLAT
layout(location = 3) flat out float v_mat;
#else
layout(location = 1) in vec3 in_normal;
#define FLAT flat
#endif
layout(location = 2) in vec4 in_color;

layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start; // xyz: translation of the mesh, w: fog start
    vec4 cam_fog_end;      // xyz: camera position, w: fog end
    vec4 light_ambient;    // xyz: unit vector towards the light, w: ambient
    vec4 fog_color;        // rgb
} pc;

layout(location = 0) FLAT out vec3 v_normal;
layout(location = 1) FLAT out vec3 v_color;
layout(location = 2) out vec3 v_rel; // position relative to the camera

void main() {
    vec3 world = in_pos + pc.offset_fog_start.xyz;
    vec4 c = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(c.x, -c.y, (c.w - c.z) * 0.5, c.w);
#ifdef LOOK
    // the material, the grain above it, and above that how well the building was looked after (look.frag): the material's sign says that the
    // red's lowest two bits tell it (worldlib's upkeep.rs)
    v_mat = in_normal4.w * 127.0 + 128.0 * (255.0 - floor(in_color.a * 255.0 + 0.5));
    if (in_normal4.w < 0.0) {
        v_mat += 128.0 + 32768.0 * mod(floor(in_color.r * 255.0 + 0.5), 4.0);
    }
#endif
    v_normal = in_normal;
    v_color = in_color.rgb;
#ifdef LOOK
    // Car and aircraft skins (carbody::surface). Carry the constant RGB565
    // paint with the flat material and interpolate the local coordinates.
    int skin = int(in_normal4.w * 127.0 + 0.5);
    if (skin >= 87 && skin <= 90) {
        ivec4 bytes = ivec4(in_color * 255.0 + 0.5);
        int xyz = bytes.r + (bytes.g << 8);
        v_mat = float(skin + ((bytes.b + (bytes.a << 8)) << 7));
        v_color = vec3(xyz & 63, (xyz >> 6) & 31, xyz >> 11);
    }
#endif
    v_rel = world - pc.cam_fog_end.xyz;
}
