#version 450
// Ground cover and the sprays of leaves on the near trees (the richer look only), instanced: from binding 0 the shape of one kind of
// plant in units of its size (worldlib's groundcover.rs), from binding 1 one record per plant in the layout of the stand-in trees
// (mesh.rs TreeInstance): x and z as unorm16 across 16 renderer units from 3 before the chunk's corner, y as unorm16 in game units,
// turn * 256 + rank, the colour and the size in game units. A plant shrinks into its foot with distance, those of low rank first, so
// that the cover thins out without an edge; the wind bends it more the higher up. Shaded by look.frag.
layout(location = 0) in vec3 in_pos;
layout(location = 1) in vec4 in_normal4; // the fourth: the material
layout(location = 2) in vec4 in_color;   // a factor on the plant's colour (200/255 is one), or the colour itself (MAT_PLAIN)
layout(location = 3) in vec4 in_at;
layout(location = 4) in vec4 in_tint;

layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start; // xyz: the chunk's corner (renderer units), w: fog start
    vec4 cam_fog_end;      // xyz: camera position, w: fog end
    vec4 light_ambient;    // xyz: unit vector towards the light, w: ambient
    vec4 wind;             // x: time (seconds), yz: where the renderer's origin is in the world, w: where the last plants have shrunk away
} pc;

layout(location = 0) out vec3 v_normal;
layout(location = 1) out vec3 v_color;
layout(location = 2) out vec3 v_rel; // position relative to the camera
layout(location = 3) flat out float v_mat;

void main() {
    uint packed_turn = uint(in_at.w * 65535.0 + 0.5);
    float turn = float(packed_turn >> 8) * (6.2831853 / 256.0);
    float rank = float(packed_turn & 255u) / 255.0;
    vec3 foot = vec3(pc.offset_fog_start.x + in_at.x * 16.0 - 3.0, pc.offset_fog_start.y + in_at.y * 655.35, pc.offset_fog_start.z + in_at.z * 16.0 - 3.0);
    float end = pc.wind.w;
    float f = clamp((end * (0.55 + 0.45 * rank) - length(foot - pc.cam_fog_end.xyz)) / (0.14 * end), 0.0, 1.0);
    if (f <= 0.0) {
        gl_Position = vec4(0.0, 0.0, -1.0, 1.0);
        v_normal = vec3(0.0, 1.0, 0.0);
        v_color = vec3(0.0);
        v_rel = vec3(0.0);
        v_mat = 0.0;
        return;
    }
    float size = floor(in_tint.a * 255.0 + 0.5) * 0.01;
    float cs = cos(turn);
    float sn = sin(turn);
    vec3 p = in_pos * (size * f);
    vec3 world = foot + vec3(p.x * cs + p.z * sn, p.y, -p.x * sn + p.z * cs);
    // the wind: a slow swell that runs over the field, and a quicker shiver
    vec2 at = world.xz + pc.wind.yz;
    float t = pc.wind.x;
    float gust = sin(t * 1.7 + at.x * 0.9 + at.y * 0.6) + 0.45 * sin(t * 4.1 + at.x * 3.7 - at.y * 2.9);
    world.xz += vec2(0.8, 0.6) * (0.085 * gust * size * f * min(in_pos.y * in_pos.y, 1.2));
    vec4 c = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(c.x, -c.y, (c.w - c.z) * 0.5, c.w);
    v_mat = in_normal4.w * 127.0;
    vec3 n = in_normal4.xyz;
    v_normal = vec3(n.x * cs + n.z * sn, n.y, -n.x * sn + n.z * cs);
    int mat = int(v_mat + 0.5);
    v_color = mat == 18 || mat == 19 ? in_color.rgb * in_tint.rgb * 1.275 : in_color.rgb;
    v_rel = world - pc.cam_fog_end.xyz;
}
