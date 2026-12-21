#version 450
// The far-terrain pass (throwaway test version): samples the colour texture at the screen position, scales it by the height texture's
// value and tints it with the first vec4 of the uniform buffer.
layout(set = 0, binding = 0) uniform sampler2D u_color;
layout(set = 0, binding = 1) uniform sampler2D u_height;
layout(set = 0, binding = 2) uniform Far {
    vec4 v[16]; // 256 bytes, written by Gpu::draw_far every frame; v[0] is the tint
} far;

layout(location = 0) in vec2 v_ndc;
layout(location = 0) out vec4 out_color;

void main() {
    vec2 uv = v_ndc * 0.5 + 0.5;
    vec3 c = texture(u_color, uv).rgb;
    float h = texture(u_height, uv).r;
    out_color = vec4(min(c * h * far.v[0].rgb, vec3(1.0)), 1.0);
}
