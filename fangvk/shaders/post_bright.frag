#version 450
// The richer look: what glows. The scene's alpha says how much of a pixel does (1 - alpha): the sun's disc (sky.frag) and the sun's glint
// on glass, water and paint (look.frag). Taken at a quarter of the size, each pixel the mean of the 4 x 4 it stands for.
layout(set = 0, binding = 0) uniform sampler2D u_scene;

layout(push_constant) uniform Post {
    vec4 cam;
    vec4 size;
    vec4 v; // x: how much of 1 - alpha is for dust, not for a glow (0: there is none); zw: one over the size of the target
} pc;

layout(location = 0) out vec4 out_color;

void main() {
    vec2 uv = gl_FragCoord.xy * pc.v.zw;
    vec2 step = pc.v.zw * 0.25; // one full-size pixel
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 4; i++) {
        vec4 c = textureLod(u_scene, uv + step * vec2((i & 1) * 2 - 1, (i >> 1) * 2 - 1), 0.0);
        sum += c.rgb * (max(1.0 - c.a - pc.v.x, 0.0) / (1.0 - pc.v.x));
    }
    out_color = vec4(sum * 0.25, 1.0);
}
