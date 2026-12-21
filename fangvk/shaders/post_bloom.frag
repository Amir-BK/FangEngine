#version 450
// The richer look: a Gaussian blur of what glows, one direction at a time (nine texels in five linear fetches).
layout(set = 0, binding = 0) uniform sampler2D u_in;

layout(push_constant) uniform Post {
    vec4 cam;
    vec4 size;
    vec4 v; // xy: the step, texture coordinates; zw: one over the size of the target
} pc;

layout(location = 0) out vec4 out_color;

void main() {
    vec2 uv = gl_FragCoord.xy * pc.v.zw;
    vec3 sum = textureLod(u_in, uv, 0.0).rgb * 0.227027;
    sum += (textureLod(u_in, uv + pc.v.xy * 1.384615, 0.0).rgb + textureLod(u_in, uv - pc.v.xy * 1.384615, 0.0).rgb) * 0.316216;
    sum += (textureLod(u_in, uv + pc.v.xy * 3.230769, 0.0).rgb + textureLod(u_in, uv - pc.v.xy * 3.230769, 0.0).rgb) * 0.070270;
    out_color = vec4(sum, 1.0);
}
