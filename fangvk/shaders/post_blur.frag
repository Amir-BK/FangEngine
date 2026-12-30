#version 450
// The richer look: bilateral blur of half-size AO+contact shadow (.rg) or, with GI, quarter-size SSGI (.rgb), along x or y.
layout(set = 0, binding = 0) uniform sampler2D u_ao;
layout(set = 0, binding = 2) uniform sampler2D u_dist;

layout(push_constant) uniform Post {
    vec4 cam;
    vec4 size; // of the full picture: width, height; samples, focus
    vec4 v;    // xy: the direction, target pixels
    vec4 tone;
    vec4 sun_view;
} pc;

layout(location = 0) out vec4 out_color;

float dist_at(ivec2 h) {
#ifdef GI
    ivec2 p = h * 4 + ivec2(2);
#else
    ivec2 p = h * 2;
#endif
    return texelFetch(u_dist, clamp(p, ivec2(0), ivec2(pc.size.xy) - 1), 0).r;
}

void main() {
    ivec2 h = ivec2(gl_FragCoord.xy);
    ivec2 last = textureSize(u_ao, 0) - 1;
    ivec2 dir = ivec2(pc.v.xy);
    float d = dist_at(h);
    float back = d - dist_at(h - dir);
    float ahead = dist_at(h + dir) - d;
    float slope = abs(back) < abs(ahead) ? back : ahead;
#ifdef GI
    vec3 sum = vec3(0.0);
    float weights = 0.0;
    for (int i = -2; i <= 2; i++) {
        ivec2 q = clamp(h + dir * i, ivec2(0), last);
        float off = abs(dist_at(q) - (d + slope * float(i)));
        float w = max(1.0 - off / (0.04 * d + 0.06), 0.001) * (abs(i) == 2 ? 0.5 : 1.0);
        sum += w * texelFetch(u_ao, q, 0).rgb;
        weights += w;
    }
    out_color = vec4(sum / weights, 1.0);
#else
    vec2 sum = vec2(0.0);
    float weights = 0.0;
    for (int i = -2; i <= 2; i++) {
        ivec2 q = clamp(h + dir * i, ivec2(0), last);
        float off = abs(dist_at(q) - (d + slope * float(i)));
        float w = max(1.0 - off / (0.02 * d + 0.03), 0.001) * (abs(i) == 2 ? 0.5 : 1.0);
        sum += w * texelFetch(u_ao, q, 0).rg;
        weights += w;
    }
    vec2 a = sum / weights;
    out_color = vec4(a.x, a.y, 1.0, 1.0);
#endif
}
