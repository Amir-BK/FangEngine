#version 450
#extension GL_GOOGLE_include_directive : require
// The shape and the light of a puff (puff.vert). A ball of dust or smoke is round noise that turns and drifts, soft to nothing at its rim,
// lit like the things round it with a bright side towards the sun; a flame is a tapering body with tongues that move up. The colour comes out
// with its alpha multiplied in, so that smoke covers what is behind it and a flame adds its light to it.
layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start;
    vec4 cam_fog_end;
    vec4 light_ambient;
    vec4 clock;
} pc;

#define LK_SET 0
#include "look.glsl"

layout(location = 0) in vec3 v_rel;
layout(location = 1) in vec2 v_uv;
layout(location = 2) flat in vec4 v_color;
layout(location = 3) flat in vec4 v_own;
layout(location = 4) flat in vec3 v_right;
layout(location = 5) flat in vec3 v_up;
layout(location = 6) in vec3 v_lit;
layout(location = 7) in vec3 v_shade;
layout(location = 8) flat in vec3 v_haze_by;
layout(location = 9) flat in vec3 v_haze_add;
layout(location = 10) in float v_high;

layout(location = 0) out vec4 out_color;

// lk_noise, and which way it grows (by the cell), from the same four numbers.
vec3 sloped(vec2 p, float freq) {
    vec2 q = p * freq;
    vec2 i = floor(q);
    vec2 f = q - i;
    ivec2 m = ivec2(int(4096.0 * freq) - 1);
    ivec2 c = ivec2(i) & m;
    ivec2 d = (c + ivec2(1)) & m;
    float a = lk_hash(c);
    float b = lk_hash(ivec2(d.x, c.y));
    float e = lk_hash(ivec2(c.x, d.y));
    float g = lk_hash(d);
    vec2 u = f * f * (3.0 - 2.0 * f);
    vec2 du = 6.0 * f * (1.0 - f);
    float low = mix(a, b, u.x);
    float high = mix(e, g, u.x);
    return vec3(mix(low, high, u.y), du.x * mix(b - a, g - e, u.y), du.y * (high - low));
}

// A flame's own light, in the colours it is to have on the screen. A small one is one tongue; a wide one is a row of tongues, each about as wide
// as a small flame, on a ragged foot.
void flame() {
    float t = pc.clock.x;
    float seed = fract(v_own.y * 0.1031);
    float x = v_uv.x * 1.5;  // in half widths
    float y = v_uv.y * 1.2;  // in heights
    float rate = 2.2 + 1.3 * fract(seed * 7.13); // (no two move in step)
    vec2 from = vec2(seed * 613.0, seed * 271.0);
    float many = clamp(v_own.w / 0.17, 1.0, 6.0);
    float broad = smoothstep(1.0, 1.9, many);
    float a = 0.0;
    float heat = 0.0;
    if (broad < 1.0) {
        float sway = lk_noise(from + vec2(x * 0.6, y * 1.4 - t * rate), 2.0) - 0.5;
        float lick = lk_noise(from * 1.7 + vec2(x * 1.1, y * 1.6 - t * rate * 1.6), 4.0) - 0.5;
        float fine = lk_noise(from * 2.3 + vec2(x * 1.9, y * 2.6 - t * rate * 2.3), 8.0) - 0.5;
        float xw = x + sway * 1.3 * y + lick * 0.5 * y;
        // the body: round at its foot, narrowing to the top, where the noise breaks it into tongues
        float body = (1.05 - 0.85 * y) * sqrt(clamp(y * 5.0 + 0.12, 0.0, 1.0));
        float d = body - abs(xw) + (lick + 0.6 * fine) * (0.15 + 1.5 * y * y) - 1.4 * max(y - 0.85, 0.0);
        a = smoothstep(-0.04, 0.34, d) * smoothstep(1.2, 0.75, y) * smoothstep(1.0, 0.82, abs(v_uv.x)) * smoothstep(1.0, 0.9, v_uv.y) * smoothstep(0.0, 0.07, y);
        heat = clamp(d * 1.1 + 0.82 - 1.5 * y + 0.5 * fine, 0.0, 1.0);
    }
    if (broad > 0.0) {
        float u = x * many;                                // in widths of a small one
        float v = y * clamp(v_own.z / 0.7, 1.0, 3.0);      // and heights
        float sway = lk_noise(from + vec2(u * 0.35, v * 0.8 - t * rate * 0.8), 2.0) - 0.5;
        u += sway * 1.1 * min(v, 1.2);
        float comb = lk_noise(from * 1.3 + vec2(u * 0.42, -t * 0.8), 2.0);
        float lick = lk_noise(from * 1.7 + vec2(u * 0.75, v - t * rate * 1.4), 4.0) - 0.5;
        float fine = lk_noise(from * 2.3 + vec2(u * 1.25, v * 1.7 - t * rate * 2.0), 8.0) - 0.5;
        float side = clamp(1.0 - x * x * 0.8, 0.0, 1.0);
        float up = y / ((0.30 + 0.80 * comb) * sqrt(side) + 0.02); // of the tongue that is here, 1 at its tip
        float d = 1.0 - up + (lick * 1.25 + fine * 0.75) * (0.35 + 0.75 * min(up, 1.3));
        float foot = smoothstep(-0.06, 0.34, v - 0.30 * (1.0 - side) + (lick * 0.5 + fine * 0.45) * 0.55);
        float thick = smoothstep(0.0, 0.4, d) * foot * smoothstep(1.0, 0.8, abs(v_uv.x)) * smoothstep(1.0, 0.9, v_uv.y);
        float hot = clamp(0.18 + 0.32 * foot + 0.45 * min(d, 0.8) - 0.5 * up + 0.9 * lick + 0.6 * fine, 0.0, 1.0);
        a = mix(a, thick, broad);
        heat = mix(heat, hot, broad);
    }
    a *= v_color.a;
    if (a <= 0.003) {
        discard;
    }
    vec3 col = mix(vec3(0.42, 0.04, 0.02), vec3(0.92, 0.26, 0.03), smoothstep(0.0, 0.36, heat));
    col = mix(col, vec3(1.0, 0.56, 0.08), smoothstep(0.36, 0.68, heat));
    col = mix(col, vec3(1.0, 0.84, 0.36), smoothstep(0.74, 1.0, heat));
    col = mix(lk_finish(v_haze_add / max(vec3(1.0) - v_haze_by, vec3(1.0e-3))), col, v_haze_by);
    // bright flames cover less than they add
    out_color = vec4(col * a, a * mix(0.9, 0.55, heat));
}

// A soft camera-facing radial explosion flash: hot white core fading smoothly into a warm halo.
void flash() {
    float r2 = dot(v_uv, v_uv);
    if (r2 >= 1.0) {
        discard;
    }
    float core = exp(-r2 * 6.5);
    float halo = pow(1.0 - r2, 2.4);
    float a = v_color.a * clamp(core + 0.55 * halo, 0.0, 1.0);
    if (a <= 0.003) {
        discard;
    }
    vec3 col = mix(v_color.rgb, vec3(1.0, 0.98, 0.96), clamp(core * 1.4, 0.0, 1.0));
    col = mix(lk_finish(v_haze_add / max(vec3(1.0) - v_haze_by, vec3(1.0e-3))), col, v_haze_by);
    out_color = vec4(col * a, a * 0.45);
}

void main() {
    if (v_own.x > 1.5) {
        flash();
        return;
    }
    if (v_own.x > 0.5) {
        flame();
        return;
    }
    float r2 = dot(v_uv, v_uv);
    if (r2 >= 1.0) {
        discard;
    }
    float r = sqrt(r2);
    float t = pc.clock.x;
    float seed = fract(v_own.y * 0.1031);
    // the pattern turns slowly, one way or the other, and billows drift through it
    float turn = v_own.z + t * (seed < 0.5 ? 0.11 : -0.11);
    mat2 rot = mat2(cos(turn), sin(turn), -sin(turn), cos(turn));
    vec2 q = rot * v_uv;
    vec2 from = vec2(seed * 613.0, seed * 271.0);
    float big = lk_noise(from + q * 0.9 + vec2(0.04, -0.07) * t, 2.0);
    vec3 mid = sloped(from * 1.7 + q * 1.1 + vec2(-0.05, -0.11) * t, 4.0);
    float n = 0.68 * big + 0.32 * mid.x;
    float dens = (1.0 - smoothstep(0.18, 1.02, r + (0.5 - n) * 0.95)) * (1.0 - smoothstep(0.70, 1.0, r));
    dens *= 1.0 + 0.30 * clamp(-v_uv.y, 0.0, 1.0); // thicker below
    float a = v_color.a * min(dens * 1.30, 1.0) * smoothstep(0.0, min(0.45 * v_own.w, 0.30) + 0.02, v_high);
    if (a <= 0.012) {
        discard;
    }
    vec3 l = normalize(pc.light_ambient.xyz);
    // a round ball with lumps: a lump is lit on the side the sun is on, where the noise falls off towards it
    vec2 sun2 = rot * vec2(dot(l, v_right), dot(l, v_up));
    float lump = clamp(-0.22 * dot(mid.yz, sun2), -0.2, 0.2);
    vec3 face = v_right * (v_uv.x * 0.9) + v_up * (v_uv.y * 0.9) - normalize(v_rel) * sqrt(1.0 - r2 * 0.81);
    float diff = clamp((dot(normalize(face), l) + 0.55) / 1.55 + 0.9 * lump, 0.0, 1.0);
    vec3 col = mix(v_shade, v_lit, diff) * (1.0 + 0.16 * (n - 0.5) + 0.12 * lump);
    out_color = vec4(col * a, a);
}
