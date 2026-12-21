#version 450
// The richer look: the blur of the half-size ambient occlusion, one direction at a time, over what lies on the same surface only (the
// depth carries on with the slope it has at the middle).
layout(set = 0, binding = 0) uniform sampler2D u_ao;
layout(set = 0, binding = 2) uniform sampler2D u_dist;

layout(push_constant) uniform Post {
    vec4 cam;
    vec4 size; // of the full picture: width, height; samples, unused
    vec4 v;    // xy: the direction, half-size pixels
} pc;

layout(location = 0) out vec4 out_color;

float dist_at(ivec2 h) {
    return texelFetch(u_dist, clamp(h * 2, ivec2(0), ivec2(pc.size.xy) - 1), 0).r;
}

void main() {
    ivec2 h = ivec2(gl_FragCoord.xy);
    ivec2 last = textureSize(u_ao, 0) - 1;
    ivec2 dir = ivec2(pc.v.xy);
    float d = dist_at(h);
    float back = d - dist_at(h - dir);
    float ahead = dist_at(h + dir) - d;
    float slope = abs(back) < abs(ahead) ? back : ahead;
    float sum = 0.0;
    float weights = 0.0;
    for (int i = -2; i <= 2; i++) {
        ivec2 q = clamp(h + dir * i, ivec2(0), last);
        float off = abs(dist_at(q) - (d + slope * float(i)));
        float w = max(1.0 - off / (0.02 * d + 0.03), 0.001) * (abs(i) == 2 ? 0.5 : 1.0);
        sum += w * texelFetch(u_ao, q, 0).r;
        weights += w;
    }
    float a = sum / weights;
    out_color = vec4(a, a, a, 1.0);
}
