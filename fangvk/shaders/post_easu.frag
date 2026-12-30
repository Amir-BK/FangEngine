#version 450
// The finished picture, drawn smaller than the frame, brought up to the frame's size along its edges: EASU of AMD FidelityFX Super Resolution 1.0.
// Adapted from ffx-fsr/ffx_fsr1.h (FsrEasuF) of https://github.com/GPUOpen-Effects/FidelityFX-FSR at a21ffb8, Copyright (c) 2021 Advanced
// Micro Devices, Inc., MIT (THIRD-PARTY-NOTICES.md). Modified: plain GLSL, exact divisions, and the twelve texels fetched one by one, not gathered.
layout(set = 0, binding = 0) uniform sampler2D u_picture;

layout(push_constant) uniform Post {
    vec4 cam;
    vec4 size; // of the picture: width, height
    vec4 v;    // of the frame: width, height
    vec4 tone;
    vec4 sun_view;
} pc;

layout(location = 0) out vec4 out_color;

vec2 g_dir = vec2(0.0);
float g_len = 0.0;
vec3 g_sum = vec3(0.0);
float g_weights = 0.0;

vec3 at(ivec2 p) {
    return texelFetch(u_picture, clamp(p, ivec2(0), ivec2(pc.size.xy) - 1), 0).rgb;
}

// twice the brightness, near enough
float luma(vec3 c) {
    return c.b * 0.5 + (c.r * 0.5 + c.g);
}

// Which way the picture changes round one texel (c; a above, b left, d right, e below), and how much like an edge that is, by weight w.
void edge(float w, float a, float b, float c, float d, float e) {
    float across = d - b;
    float x = clamp(abs(across) / max(max(abs(d - c), abs(c - b)), 1.0e-5), 0.0, 1.0);
    float down = e - a;
    float y = clamp(abs(down) / max(max(abs(e - c), abs(c - a)), 1.0e-5), 0.0, 1.0);
    g_dir += vec2(across, down) * w;
    g_len += (x * x + y * y) * w;
}

// One texel's share: a Lanczos-like window turned along the edge and stretched.
void tap(vec2 off, vec2 dir, vec2 stretch, float lobe, float clip, vec3 c) {
    vec2 v = vec2(off.x * dir.x + off.y * dir.y, off.y * dir.x - off.x * dir.y) * stretch;
    float d2 = min(dot(v, v), clip);
    float base = 0.4 * d2 - 1.0;
    float window = lobe * d2 - 1.0;
    float w = (1.5625 * base * base - 0.5625) * window * window;
    g_sum += c * w;
    g_weights += w;
}

void main() {
    //     b c
    //   e f g h     the texels round the place, which lies between f, g, j and k
    //   i j k l
    //     n o
    vec2 place = gl_FragCoord.xy * pc.size.xy / pc.v.xy - 0.5;
    ivec2 f0 = ivec2(floor(place));
    vec2 p = place - vec2(f0);
    vec3 b = at(f0 + ivec2(0, -1));
    vec3 c = at(f0 + ivec2(1, -1));
    vec3 e = at(f0 + ivec2(-1, 0));
    vec3 f = at(f0);
    vec3 g = at(f0 + ivec2(1, 0));
    vec3 h = at(f0 + ivec2(2, 0));
    vec3 i = at(f0 + ivec2(-1, 1));
    vec3 j = at(f0 + ivec2(0, 1));
    vec3 k = at(f0 + ivec2(1, 1));
    vec3 l = at(f0 + ivec2(2, 1));
    vec3 n = at(f0 + ivec2(0, 2));
    vec3 o = at(f0 + ivec2(1, 2));
    float bl = luma(b), cl = luma(c), el = luma(e), fl = luma(f), gl = luma(g), hl = luma(h);
    float il = luma(i), jl = luma(j), kl = luma(k), ll = luma(l), nl = luma(n), ol = luma(o);

    edge((1.0 - p.x) * (1.0 - p.y), bl, el, fl, gl, jl);
    edge(p.x * (1.0 - p.y), cl, fl, gl, hl, kl);
    edge((1.0 - p.x) * p.y, fl, il, jl, kl, nl);
    edge(p.x * p.y, gl, jl, kl, ll, ol);

    float d2 = dot(g_dir, g_dir);
    vec2 dir = d2 < 1.0 / 32768.0 ? vec2(1.0, 0.0) : g_dir * inversesqrt(d2);
    float len = g_len * 0.5;
    len *= len;
    // 1 upright or level, the root of 2 on the diagonal
    float longer = dot(dir, dir) / max(abs(dir.x), abs(dir.y));
    vec2 stretch = vec2(1.0 + (longer - 1.0) * len, 1.0 - 0.5 * len);
    float lobe = 0.5 + ((0.25 - 0.04) - 0.5) * len;
    float clip = 1.0 / lobe;

    tap(vec2(0.0, -1.0) - p, dir, stretch, lobe, clip, b);
    tap(vec2(1.0, -1.0) - p, dir, stretch, lobe, clip, c);
    tap(vec2(-1.0, 1.0) - p, dir, stretch, lobe, clip, i);
    tap(vec2(0.0, 1.0) - p, dir, stretch, lobe, clip, j);
    tap(vec2(0.0, 0.0) - p, dir, stretch, lobe, clip, f);
    tap(vec2(-1.0, 0.0) - p, dir, stretch, lobe, clip, e);
    tap(vec2(1.0, 1.0) - p, dir, stretch, lobe, clip, k);
    tap(vec2(2.0, 1.0) - p, dir, stretch, lobe, clip, l);
    tap(vec2(2.0, 0.0) - p, dir, stretch, lobe, clip, h);
    tap(vec2(1.0, 0.0) - p, dir, stretch, lobe, clip, g);
    tap(vec2(1.0, 2.0) - p, dir, stretch, lobe, clip, o);
    tap(vec2(0.0, 2.0) - p, dir, stretch, lobe, clip, n);

    // (no brighter and no darker than the four nearest: no ringing)
    vec3 low = min(min(f, g), min(j, k));
    vec3 high = max(max(f, g), max(j, k));
    out_color = vec4(min(high, max(low, g_sum / g_weights)), 1.0);
}
