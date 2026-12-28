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

const mat2 R1 = mat2(0.8, 0.6, -0.6, 0.8);
const mat2 R2 = mat2(0.6, -0.8, 0.8, 0.6);

// A flame's own light, in the colours it is to have on the screen. A small one is one tongue; a wide one is a row of tongues, each about as wide
// as a small flame, on a ragged foot.
void flame() {
    float t = pc.clock.x;
    float seed = fract(v_own.y * 0.1031);
    float x = v_uv.x * 1.55;  // in half widths
    float y = v_uv.y * 1.25;  // in heights
    float wind_x = v_lit.x;
    float wind_mag = v_lit.y;
    x -= wind_x * y * y * 0.32;
    float rate = (2.2 + 1.3 * fract(seed * 7.13)) * (1.0 + 0.45 * wind_mag); // (no two move in step)
    vec2 from = vec2(seed * 613.0, seed * 271.0);
    float many = clamp(v_own.w / 0.17, 1.0, 6.0);
    float broad = smoothstep(1.0, 1.9, many);
    float d = -1.0;
    float a = 0.0;
    float heat = 0.0;
    float edge_mask = smoothstep(1.0, 0.80, abs(v_uv.x)) * smoothstep(1.0, 0.88, v_uv.y);
    if (broad < 1.0) {
        vec2 p = vec2(x, y);
        float sway = lk_noise(from + vec2(p.x * 0.65, p.y * 1.3 - t * rate), 2.0) - 0.5;
        vec2 warped = R1 * vec2(p.x * 1.05 + sway * 0.55, p.y * 1.55 - t * rate * 1.55);
        float lick = lk_noise(from * 1.7 + warped, 4.0) - 0.5;
        float ridge = 1.0 - abs(2.0 * lk_noise(from * 2.3 + R2 * vec2(p.x * 1.8 + lick * 0.5, p.y * 2.4 - t * rate * 2.2), 8.0) - 1.0);
        float fine = ridge - 0.5;
        float xw = x + sway * 1.25 * y + lick * 0.55 * y;
        // the body: round at its foot, narrowing to the top, where rotated turbulence breaks it into licking tongues and tip wisps
        float body = (1.08 - 0.88 * y) * sqrt(clamp(y * 5.2 + 0.12, 0.0, 1.0));
        float dn = body - abs(xw) + (lick * 0.95 + 0.72 * fine) * (0.16 + 1.55 * y * y) - 1.35 * max(y - 0.82, 0.0);
        float wisp = smoothstep(0.62, 0.88, ridge) * smoothstep(0.55, 0.85, y) * smoothstep(1.22, 0.92, y) * smoothstep(0.95, 0.25, abs(xw));
        a = clamp(smoothstep(-0.04, 0.30, dn) * smoothstep(1.24, 0.72, y) * edge_mask * smoothstep(0.0, 0.06, y) + wisp * 0.55 * edge_mask, 0.0, 1.0);
        heat = clamp(dn * 0.95 + 0.62 - 1.38 * y + 0.42 * fine + 0.12 * (1.0 - smoothstep(0.0, 0.30, y)), 0.0, 1.0);
        d = dn;
    }
    if (broad > 0.0) {
        float u = x * many;                                // in widths of a small one
        float v = y * clamp(v_own.z / 0.7, 1.0, 3.0);      // and heights
        float sway = lk_noise(from + vec2(u * 0.35, v * 0.8 - t * rate * 0.8), 2.0) - 0.5;
        u += sway * 1.15 * min(v, 1.25);
        float comb = lk_noise(from * 1.3 + vec2(u * 0.42, -t * 0.85), 2.0);
        vec2 uw = R1 * vec2(u * 0.72, v - t * rate * 1.45);
        float lick = lk_noise(from * 1.7 + uw, 4.0) - 0.5;
        float ridge = 1.0 - abs(2.0 * lk_noise(from * 2.3 + R2 * vec2(u * 1.2 + lick * 0.45, v * 1.65 - t * rate * 2.05), 8.0) - 1.0);
        float fine = ridge - 0.5;
        float side = clamp(1.0 - x * x * 0.76, 0.0, 1.0);
        float up = y / ((0.30 + 0.82 * comb) * sqrt(side) + 0.02); // of the tongue that is here, 1 at its tip
        float db = 1.0 - up + (lick * 1.20 + fine * 0.85) * (0.34 + 0.78 * min(up, 1.3));
        float foot = smoothstep(-0.06, 0.32, v - 0.30 * (1.0 - side) + (lick * 0.5 + fine * 0.45) * 0.55);
        float thick = smoothstep(0.0, 0.36, db) * foot * edge_mask;
        float hot = clamp(0.14 + 0.28 * foot + 0.42 * min(db, 0.80) - 0.58 * up + 0.75 * lick + 0.52 * fine, 0.0, 1.0);
        d = mix(d, db, broad);
        a = mix(a, thick, broad);
        heat = mix(heat, hot, broad);
    }
    float glow_a = smoothstep(-0.28, 0.08, d) * (1.0 - smoothstep(0.06, 0.42, d)) * edge_mask * smoothstep(0.0, 0.08, y) * smoothstep(1.24, 0.68, y) * 0.22 * v_color.a;
    a *= v_color.a;
    if (a + glow_a <= 0.003) {
        discard;
    }
    // incandescent blackbody palette: crimson -> vivid orange -> amber -> gold -> tight white-hot core
    vec3 col = mix(vec3(0.68, 0.07, 0.01), vec3(0.96, 0.24, 0.02), smoothstep(0.0, 0.35, heat));
    col = mix(col, vec3(1.00, 0.54, 0.06), smoothstep(0.35, 0.68, heat));
    col = mix(col, vec3(1.00, 0.82, 0.28), smoothstep(0.68, 0.88, heat));
    col = mix(col, vec3(1.00, 0.96, 0.78), smoothstep(0.88, 1.00, heat));
    vec3 haze_col = lk_finish(v_haze_add / max(vec3(1.0) - v_haze_by, vec3(1.0e-3)));
    col = mix(haze_col, col, v_haze_by);
    vec3 halo_col = mix(haze_col, vec3(0.95, 0.26, 0.03), v_haze_by);
    vec3 emit = col * a + halo_col * glow_a;
    // hot white-gold cores cover more (blooming strongly with BURNS and preventing green-channel washout on overlap); cool crimson edges stay translucent with no dark fringe
    float cover = a * mix(0.42, 0.82, smoothstep(0.15, 0.85, heat));
    out_color = vec4(min(emit, vec3(1.0)), clamp(cover, 0.0, 1.0));
}

// A soft camera-facing radial explosion flash: hot white core fading smoothly into a warm energetic halo.
void flash() {
    float r2 = dot(v_uv, v_uv);
    if (r2 >= 1.0) {
        discard;
    }
    float ang = atan(v_uv.y, v_uv.x);
    float rays = 0.82 + 0.18 * sin(ang * 11.0 + pc.clock.x * 23.0) * sin(ang * 7.0 - 1.3);
    float core = exp(-r2 * 6.5);
    float halo = pow(1.0 - r2, 2.2) * rays;
    float a = v_color.a * clamp(core + 0.58 * halo, 0.0, 1.0);
    if (a <= 0.003) {
        discard;
    }
    vec3 col = mix(v_color.rgb, vec3(1.0, 0.98, 0.96), clamp(core * 1.4, 0.0, 1.0));
    col = mix(lk_finish(v_haze_add / max(vec3(1.0) - v_haze_by, vec3(1.0e-3))), col, v_haze_by);
    out_color = vec4(col * a, a * mix(0.30, 0.72, core));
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
    float big = lk_noise(from + q * 0.85 + vec2(0.03, -0.09) * t, 2.0);
    vec2 warp = vec2(big - 0.5, 0.5 - big) * 0.22;
    vec3 mid = sloped(from * 1.7 + R1 * (q * 1.15 + warp) + vec2(-0.04, -0.14) * t, 4.0);
    float fine = lk_noise(from * 2.9 + R1 * q * 2.1 + vec2(0.05, -0.22) * t, 8.0);
    float n = 0.54 * big + 0.32 * mid.x + 0.14 * fine;
    float dens = (1.0 - smoothstep(0.18, 1.02, r + (0.5 - n) * 0.95)) * (1.0 - smoothstep(0.70, 1.0, r));
    dens *= 1.0 + 0.30 * clamp(-v_uv.y, 0.0, 1.0); // thicker below
    float a = v_color.a * min(dens * 1.30, 1.0) * smoothstep(0.0, min(0.45 * v_own.w, 0.30) + 0.02, v_high);
    if (a <= 0.012) {
        discard;
    }
    vec3 l = normalize(pc.light_ambient.xyz);
    // a round ball with lumps: transform rotated gradient back to q space so highlights align with billows
    vec2 sun2 = rot * vec2(dot(l, v_right), dot(l, v_up));
    vec2 grad = mid.yz * R1;
    float lump = clamp(-0.26 * dot(grad, sun2), -0.24, 0.24);
    vec3 face = v_right * (v_uv.x * 0.9) + v_up * (v_uv.y * 0.9) - normalize(v_rel) * sqrt(1.0 - r2 * 0.81);
    float diff = clamp((dot(normalize(face), l) + 0.55) / 1.55 + 0.95 * lump, 0.0, 1.0);
    float cavity = mix(0.84, 1.08, smoothstep(0.24, 0.82, n));
    vec3 col = mix(v_shade, v_lit, diff) * cavity * (1.0 + 0.16 * (n - 0.5) + 0.12 * lump);
    // subtle sun forward-scattering silver lining along thin outer wisps
    float rim = (1.0 - smoothstep(0.14, 0.82, dens)) * smoothstep(0.04, 0.42, dens);
    col += v_haze_by * (rim * 0.85 + 0.12 * n);
    // warm fire/ember under-glow inside smoke puffs over flames or inside explosion fireballs
    float ember = max(-v_own.x, 0.0);
    if (ember > 0.001) {
        float under = smoothstep(0.55, -0.85, v_uv.y);
        float crevice = smoothstep(0.76, 0.22, n);
        float hot = ember * mix(under * 0.85, 0.32 + 0.68 * crevice, smoothstep(0.45, 0.95, ember));
        vec3 glow_col = mix(v_haze_add, vec3(1.0, 0.68, 0.18), smoothstep(0.55, 1.0, hot) * 0.55);
        col += glow_col * hot * (0.55 + 0.45 * dens);
    }
    col = min(col, vec3(1.0));
    out_color = vec4(col * a, a);
}
