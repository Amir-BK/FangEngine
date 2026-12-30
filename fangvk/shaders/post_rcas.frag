#version 450
// After post_easu.frag: sharpens the picture as far as its neighbours leave room for: RCAS of AMD FidelityFX Super Resolution 1.0.
// Adapted from ffx-fsr/ffx_fsr1.h (FsrRcasF) of https://github.com/GPUOpen-Effects/FidelityFX-FSR at a21ffb8, Copyright (c) 2021 Advanced
// Micro Devices, Inc., MIT (THIRD-PARTY-NOTICES.md). Modified: plain GLSL, exact divisions, always with its restraint on what looks like noise, and
// with one more: faint differences are left as they are.
layout(set = 0, binding = 0) uniform sampler2D u_picture;

layout(push_constant) uniform Post {
    vec4 cam;
    vec4 size;
    vec4 v; // of the frame: width, height; z: how sharp, 0 to 1
    vec4 tone;
    vec4 sun_view;
} pc;

layout(location = 0) out vec4 out_color;

vec3 at(ivec2 p) {
    return texelFetch(u_picture, clamp(p, ivec2(0), ivec2(pc.v.xy) - 1), 0).rgb;
}

float luma(vec3 c) {
    return c.b * 0.5 + (c.r * 0.5 + c.g);
}

void main() {
    //     b
    //   d e f
    //     h
    ivec2 p = ivec2(gl_FragCoord.xy);
    vec3 b = at(p + ivec2(0, -1));
    vec3 d = at(p + ivec2(-1, 0));
    vec3 e = at(p);
    vec3 f = at(p + ivec2(1, 0));
    vec3 h = at(p + ivec2(0, 1));
    float bl = luma(b), dl = luma(d), el = luma(e), fl = luma(f), hl = luma(h);
    float range = max(max(max(bl, dl), max(el, fl)), hl) - min(min(min(bl, dl), min(el, fl)), hl);
    float noise = clamp(abs(0.25 * (bl + dl + fl + hl) - el) / max(range, 1.0e-5), 0.0, 1.0);
    vec3 low = min(min(b, d), min(f, h));
    vec3 high = max(max(b, d), max(f, h));
    // how much may be taken off before a channel leaves 0 to 1
    vec3 down = min(low, e) / max(4.0 * high, vec3(1.0e-5));
    vec3 up = (1.0 - max(high, e)) / min(4.0 * low - 4.0, vec3(-1.0e-5));
    vec3 lobes = max(-down, up);
    float lobe = max(-0.1875, min(max(max(lobes.r, lobes.g), lobes.b), 0.0)) * pc.v.z;
    // (and not where hardly anything differs: the grain of bark, a road or the sky would come out as speckles)
    lobe *= (1.0 - 0.5 * noise) * clamp((range - 0.02) * 10.0, 0.0, 1.0);
    out_color = vec4((lobe * (b + d + f + h) + e) / (4.0 * lobe + 1.0), 1.0);
}
