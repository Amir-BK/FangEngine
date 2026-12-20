#version 450
// The sky: the view ray's elevation picks a colour from the horizon (the fog colour, which the distant scenery fades into)
// up to the zenith colour, plus a soft glow towards the light.
layout(push_constant) uniform Sky {
    vec4 top;         // rgb
    vec4 horizon;     // rgb
    vec4 fwd_tan_x;   // xyz: camera forward, w: tan(fov_x / 2)
    vec4 right_tan_y; // xyz: camera right, w: tan(fov_y / 2)
    vec4 up;          // xyz: camera up
    vec4 light;       // xyz: unit vector towards the light, w: glow strength
} pc;

layout(location = 0) in vec2 v_ndc;
layout(location = 0) out vec4 out_color;

void main() {
    vec3 ray = pc.fwd_tan_x.xyz + (v_ndc.x * pc.fwd_tan_x.w) * pc.right_tan_y.xyz - (v_ndc.y * pc.right_tan_y.w) * pc.up.xyz;
    ray = normalize(ray);
    float t = clamp(ray.y / 0.55, 0.0, 1.0);
    t = t * (2.0 - t); // eases out: no visible edge at the horizon
    vec3 col = mix(pc.horizon.rgb, pc.top.rgb, t);
    float g = pow(max(dot(ray, pc.light.xyz), 0.0), 40.0) * smoothstep(-0.05, 0.12, ray.y);
    col += vec3(1.0, 0.93, 0.78) * (pc.light.w * g);
    out_color = vec4(min(col, vec3(1.0)), 1.0);
}
