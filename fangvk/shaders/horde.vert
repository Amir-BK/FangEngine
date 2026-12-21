#version 450
// Instanced posed meshes (a crowd): the vertex format of world.vert (position, normal, colour) from binding 0 and, from binding 1
// with one entry per instance, the first three rows of the instance's model matrix (a rotation, one uniform scale and a translation
// in the renderer's space) and a colour tint. Shaded by world.frag, so lighting and fog are those of every other mesh; the normal
// leaves here rotated (and scaled; world.frag normalizes).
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
layout(location = 3) in vec4 in_row0;
layout(location = 4) in vec4 in_row1;
layout(location = 5) in vec4 in_row2;
layout(location = 6) in vec4 in_tint;

layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start; // xyz: translation added after the instance's matrix (zero for a crowd), w: fog start
    vec4 cam_fog_end;      // xyz: camera position, w: fog end
    vec4 light_ambient;    // xyz: unit vector towards the light, w: ambient
    vec4 fog_color;        // rgb
} pc;

layout(location = 0) FLAT out vec3 v_normal;
layout(location = 1) FLAT out vec3 v_color;
layout(location = 2) out vec3 v_rel; // position relative to the camera

void main() {
    vec4 p = vec4(in_pos, 1.0);
    vec3 world = vec3(dot(in_row0, p), dot(in_row1, p), dot(in_row2, p)) + pc.offset_fog_start.xyz;
    vec4 c = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(c.x, -c.y, (c.w - c.z) * 0.5, c.w);
#ifdef LOOK
    v_mat = in_normal4.w * 127.0;
#endif
    v_normal = vec3(dot(in_row0.xyz, in_normal), dot(in_row1.xyz, in_normal), dot(in_row2.xyz, in_normal));
    v_color = in_color.rgb * in_tint.rgb;
    v_rel = world - pc.cam_fog_end.xyz;
}
