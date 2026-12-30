#version 450
// Birds: nearly black, unlit (seen against the sky they are silhouettes), with the scenery's linear distance fog.
layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start;
    vec4 cam_fog_end;
    vec4 light_ambient;
    vec4 fog_color;
} pc;

layout(location = 0) in vec3 v_rel;

layout(location = 0) out vec4 out_color;

void main() {
    float fog_start = pc.offset_fog_start.w;
    float fog_end = pc.cam_fog_end.w;
    float f = clamp((length(v_rel) - fog_start) / max(fog_end - fog_start, 1.0e-4), 0.0, 1.0);
#ifdef LOOK
    vec3 bird = vec3(0.075, 0.07, 0.085);
    vec3 fog = pc.fog_color.rgb;
    bird = bird * (bird * (bird * 0.305306011 + 0.682171111) + 0.012522878);
    fog = fog * (fog * (fog * 0.305306011 + 0.682171111) + 0.012522878);
    out_color = vec4(mix(bird, fog, f), 0.0);
    return;
#endif
    out_color = vec4(mix(vec3(0.075, 0.07, 0.085), pc.fog_color.rgb, f), 1.0);
}
