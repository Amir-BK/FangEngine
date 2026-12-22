#version 450
// The distant road strips (tree.vert's road mode): world.frag's shading (colour * (ambient + (1 - ambient) * max(n.l, 0)), then the
// linear distance fog), and an alpha: a strip widened to stay a solid line on screen is blended over the ground by how much of it is real.
// The alpha is the normal's length (tree.vert), so the tree pipeline, which shares that vertex shader with world.frag, gains no output.
layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start;
    vec4 cam_fog_end;
    vec4 light_ambient;
    vec4 fog_color;
} pc;

layout(location = 0) flat in vec3 v_normal;
layout(location = 1) flat in vec3 v_color;
layout(location = 2) in vec3 v_rel;

layout(location = 0) out vec4 out_color;

void main() {
    float l2 = dot(v_normal, v_normal);
    float diff = 0.0;
    if (l2 > 1.0e-8) {
        diff = max(dot(v_normal, pc.light_ambient.xyz) * inversesqrt(l2), 0.0);
    }
    float ambient = pc.light_ambient.w;
    float lit = min(ambient + (1.0 - ambient) * diff, 1.0);
    vec3 col = v_color * lit;
    float fog_start = pc.offset_fog_start.w;
    float fog_end = pc.cam_fog_end.w;
    float f = clamp((length(v_rel) - fog_start) / max(fog_end - fog_start, 1.0e-4), 0.0, 1.0);
    out_color = vec4(mix(col, pc.fog_color.rgb, f), min(sqrt(l2), 1.0));
}
