#version 450
#extension GL_GOOGLE_include_directive : require
// The scenery in the richer look (FANG_VK_LOOK=1): sunlight with shadows, sky light, and a pattern for every material worked out from the
// place in the world (no textures, no texture coordinates). The material is the number in the fourth byte of the vertex's normal
// (fang::batch's MAT_ constants). Patterns fade out before they get smaller than a pixel, so they do not shimmer.
layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start;
    vec4 cam_fog_end;
    vec4 light_ambient;
    vec4 fog_color;
} pc;

layout(set = 0, binding = 0) uniform sampler2DShadow u_shadow;
layout(set = 0, binding = 1) uniform Look {
    mat4 cascade[4]; // from the renderer's space to the shadow map of each distance: x and y 0 to 1, z the depth
    vec4 texel;      // the size of one texel of each, renderer units
    vec4 origin;     // where the renderer's origin is in the world (x, z; repeats every 4096 units)
} lk;

layout(location = 0) in vec3 v_normal;
layout(location = 1) in vec3 v_color;
layout(location = 2) in vec3 v_rel;
layout(location = 3) flat in float v_mat;

layout(location = 0) out vec4 out_color;

#include "look.glsl"

const int SIDING = 1;
const int BRICK = 2;
const int PLASTER = 3;
const int SHINGLE = 4;
const int TILE = 5;
const int GROUND = 6;
const int ASPHALT = 7;
const int GLASS = 8;
const int FOLIAGE = 9;
const int WATER = 10;
const int WOOD = 11;
const int BARK = 12;
const int ROCK = 13;
const int CONCRETE = 14;
const int DIRT = 15;
const int ENAMEL = 17;
const int GRASS = 18;
const int LEAF = 19;

// How much of the sun reaches the point: the finest shadow map it is inside, nine taps of the hardware's 2 x 2 filter.
float sun_shadow(vec3 pos, vec3 n, float nl) {
    for (int i = 0; i < 4; i++) {
        vec3 p = pos + n * (lk.texel[i] * (1.0 + 2.0 * (1.0 - nl)));
        vec3 s = (lk.cascade[i] * vec4(p, 1.0)).xyz;
        vec2 e = abs(s.xy - 0.5);
        float m = max(e.x, e.y);
        if (m > 0.492 || s.z <= 0.0 || s.z >= 1.0) {
            continue;
        }
        vec2 base = vec2(float(i & 1), float(i >> 1)) * 0.5;
        float t = 1.0 / 4096.0;
        float sum = 0.0;
        for (int y = -1; y <= 1; y++) {
            for (int x = -1; x <= 1; x++) {
                sum += texture(u_shadow, vec3(base + s.xy * 0.5 + vec2(float(x), float(y)) * t, s.z));
            }
        }
        sum /= 9.0;
        return i == 3 ? mix(sum, 1.0, smoothstep(0.42, 0.492, m)) : sum;
    }
    return 1.0;
}

// 1 while a pattern of `size` units is several pixels wide, 0 when it is smaller than about two.
float seen(float size, float pixel) {
    return clamp(1.6 - 3.2 * pixel / size, 0.0, 1.0);
}

// What the ground and the blades of grass on it have alike, so that a tuft grows out of the colour under it: wide patches, and
// darker and dried ones. `c` is the noise of the patches a step across.
vec3 meadow(vec3 col, vec2 p, float pixel, float c) {
    float green = clamp((col.g - max(col.r, col.b)) * 14.0, 0.0, 1.0);
    col = lk_ground(col, p, pixel);
    float s3 = seen(0.25, pixel);
    col *= 1.0 + 0.45 * s3 * (c - 0.5);
    col = mix(col, col * vec3(0.72, 0.88, 0.70), green * 0.5 * smoothstep(0.55, 0.9, c) * s3);
    float straw = smoothstep(0.62, 0.86, lk_noise(p + 29.0, 1.0)) * seen(1.0, pixel);
    return mix(col, col * vec3(1.24, 1.08, 0.72), green * 0.5 * straw);
}

// A thin line (a joint, a lip) `width` units wide: how much of it to draw, fading to its average before it is a pixel wide.
float line_seen(float width, float pixel) {
    return clamp(1.5 * width / pixel - 0.5, 0.0, 1.0);
}

void main() {
    vec3 n = normalize(v_normal);
    vec3 l = pc.light_ambient.xyz;
    vec3 pos = v_rel + pc.cam_fog_end.xyz;
    vec3 w = pos + vec3(lk.origin.x, 0.0, lk.origin.y);
    vec3 view = normalize(v_rel);
    vec3 dx = dFdx(v_rel);
    vec3 dy = dFdy(v_rel);
    float pixel = max(length(dx), length(dy)); // the size of a pixel on the surface, units
    vec3 col = lk_linear(v_color);
    int mat = int(v_mat + 0.5);
    float spec = 0.0;   // strength of the sun's reflection
    float gloss = 20.0;
    float mirror = 0.0; // share of the sky's reflection
    float wrap = 0.0;   // light that goes round (leaves)
    float through = 0.0; // light that comes through from behind (leaves and blades against the sun)
    // along the wall (horizontal) and up it, or across a roof and down its slope
    vec2 flat_n = length(n.xz) > 0.02 ? normalize(n.xz) : vec2(1.0, 0.0);
    float along = dot(w.xz, vec2(-flat_n.y, flat_n.x));
    float up = abs(n.y) > 0.98 ? dot(w.xz, flat_n) : w.y / sqrt(max(1.0 - n.y * n.y, 0.02));

    if (mat == SIDING) {
        // boards 18 cm high, each a little different, with a shadow under the lip of the one above
        float b = up / 0.06;
        float k = floor(b);
        float f = b - k;
        float s = seen(0.06, pixel);
        float tone = lk_hash(ivec2(int(k), int(floor(along / 1.3 + 0.37 * k))));
        col *= 1.0 + s * (0.10 * (tone - 0.5) - 0.42 * mix(0.11, smoothstep(0.80, 0.97, f), line_seen(0.007, pixel)) + 0.05 * f);
        n = normalize(n + vec3(0.0, -0.10 * s, 0.0));
        col *= 0.93 + 0.14 * lk_noise(vec2(along, up), 0.5);
    } else if (mat == BRICK) {
        float row = up / 0.030;
        float k = floor(row);
        float c = along / 0.085 + 0.5 * mod(k, 2.0);
        vec2 f = vec2(fract(c), row - k);
        float s = seen(0.045, pixel);
        float mortar = max(smoothstep(0.90, 0.96, f.x), smoothstep(0.80, 0.90, f.y));
        float tone = lk_hash(ivec2(int(floor(c)), int(k)));
        vec3 brick = col * vec3(0.92, 0.60, 0.48) * (0.78 + 0.45 * tone);
        vec3 far_brick = col * vec3(0.92, 0.66, 0.56);
        float ms = line_seen(0.0045, pixel);
        col = mix(far_brick, mix(brick, col * 0.95, mix(0.20, mortar, ms)), s);
        col *= 0.90 + 0.20 * lk_noise(vec2(along, up), 0.5);
    } else if (mat == PLASTER) {
        float a = lk_noise(vec2(along, up), 1.0) * 0.6 + lk_noise(vec2(along, up), 8.0) * 0.4;
        col *= 0.90 + 0.18 * a;
        col *= 1.0 - 0.10 * seen(0.03, pixel) * lk_noise(vec2(along, up), 64.0);
    } else if (mat == SHINGLE) {
        if (n.y > 0.98) { // a flat roof: gravel
            col *= 0.82 + 0.22 * lk_noise(w.xz, 2.0) + 0.20 * seen(0.05, pixel) * (lk_noise(w.xz, 32.0) - 0.5);
        } else {
            float row = up / 0.075;
            float k = floor(row);
            float f = row - k;
            float c = along / 0.10 + 0.5 * mod(k, 2.0) + 0.2 * lk_hash(ivec2(int(k), 7));
            float s = seen(0.075, pixel);
            float tone = lk_hash(ivec2(int(floor(c)), int(k)));
            float gap = smoothstep(0.92, 0.98, fract(c));
            col *= 1.0 + s * (0.34 * (tone - 0.5) - 0.45 * mix(0.07, smoothstep(0.86, 1.0, 1.0 - f), line_seen(0.007, pixel)) - 0.25 * mix(0.05, gap, line_seen(0.005, pixel)));
            col *= 0.88 + 0.24 * lk_noise(vec2(along, up), 0.5);
        }
    } else if (mat == TILE) {
        // corrugated: round ribs down the slope and a step at every row
        float c = along / 0.09;
        float s = seen(0.09, pixel);
        float wave = sin(c * 6.2831853);
        vec3 t = vec3(-flat_n.y, 0.0, flat_n.x);
        n = normalize(n + t * (0.55 * s * wave));
        float f = fract(up / 0.13);
        col *= 1.0 - s * 0.35 * smoothstep(0.12, 0.0, f);
        col *= 0.88 + 0.24 * lk_noise(vec2(along, up), 1.0);
    } else if (mat == GROUND) {
        // patches, tufts and blades; steep or stony ground keeps its own colour and only gets grain
        float green = clamp((col.g - max(col.r, col.b)) * 14.0, 0.0, 1.0);
        float sand = (1.0 - green) * smoothstep(0.30, 0.45, col.r) * clamp((col.r - col.b) * 5.0 - 0.3, 0.0, 1.0);
        float c = lk_noise(w.xz + 11.0, 4.0);
        float d = lk_noise(w.xz * mat2(0.8, 0.6, -0.6, 0.8) , 16.0);
        float e = lk_noise(w.xz, 64.0);
        float s4 = seen(0.06, pixel);
        float s5 = seen(0.016, pixel);
        col = meadow(col, w.xz, pixel, c);
        col *= 1.0 + 0.60 * s4 * (d - 0.5) + 0.60 * s5 * (e - 0.5);
        // small stones and fallen bits near the eye
        col *= 1.0 - seen(0.03, pixel) * (0.30 * smoothstep(0.82, 0.96, lk_noise(w.xz + 7.0, 32.0)) - 0.01);
        // the wind's ripples on sand
        col *= 1.0 + 0.065 * sand * seen(0.5, pixel) * sin(dot(w.xz, vec2(9.0, 6.0)) + 7.0 * lk_noise(w.xz, 1.0));
        // tufts stand up: roughen the normal near the eye
        float g = 0.70 * s4;
        n = normalize(n + vec3((d - 0.5) * g, 0.0, (c - 0.5) * g));
    } else if (mat == ASPHALT) {
        float a = lk_noise(w.xz, 0.25);
        float b = lk_noise(w.xz, 2.0);
        float grain = lk_noise(w.xz, 64.0);
        col = mix(col, vec3(dot(col, vec3(0.30, 0.59, 0.11))), 0.75);
        col *= 0.70 + 0.16 * a + 0.12 * b + 0.30 * seen(0.016, pixel) * (grain - 0.5);
        spec = 0.10;
        gloss = 12.0;
    } else if (mat == GLASS) {
        col *= 0.10;
        mirror = 0.12 + 0.75 * pow(1.0 - max(dot(-view, n), 0.0), 4.0);
        spec = 1.6;
        gloss = 220.0;
    } else if (mat == ENAMEL) {
        mirror = 0.05 + 0.45 * pow(1.0 - max(dot(-view, n), 0.0), 4.0);
        spec = 0.9;
        gloss = 70.0;
    } else if (mat == FOLIAGE) {
        vec2 q = vec2(w.x + 0.7 * w.y, w.z - 0.6 * w.y);
        float a = lk_noise(q, 4.0);
        float b = lk_noise(q + 3.0, 16.0);
        float c = lk_noise(q + 9.0, 8.0);
        float s = seen(0.06, pixel);
        col = lk_green(col);
        col *= 0.72 + 0.42 * a + 0.90 * s * (b - 0.5);
        // bunches of leaves: dark between them, light on their tips
        col *= 1.0 + seen(0.125, pixel) * (0.34 * smoothstep(0.50, 0.85, c) - 0.48 * smoothstep(0.50, 0.20, c));
        col = mix(col, col * vec3(1.25, 1.1, 0.7), 0.35 * b);
        n = normalize(n + 0.7 * seen(0.2, pixel) * vec3(a - 0.5, 0.0, b - 0.5) + 0.8 * seen(0.125, pixel) * vec3(c - 0.5, b - 0.5, a - c));
        wrap = 0.35;
        through = 0.08;
    } else if (mat == GRASS) {
        col = meadow(col, w.xz, min(pixel, length(v_rel) * 0.0015), lk_noise(w.xz + 11.0, 4.0));
        wrap = 0.35;
        through = 0.08;
    } else if (mat == LEAF) {
        col = lk_green(col);
        col *= 0.90 + 0.22 * lk_noise(vec2(w.x + 0.7 * w.y, w.z - 0.6 * w.y), 16.0);
        wrap = 0.45;
        through = 0.18;
    } else if (mat == WATER) {
        float s = seen(0.12, pixel);
        float a = lk_noise(w.xz, 1.0) - lk_noise(w.xz + vec2(0.35, 0.0), 1.0);
        float b = lk_noise(w.xz, 1.0) - lk_noise(w.xz + vec2(0.0, 0.35), 1.0);
        float c = lk_noise(w.xz, 8.0) - lk_noise(w.xz + vec2(0.05, 0.0), 8.0);
        n = normalize(vec3(0.10 * a + 0.05 * s * c, 1.0, 0.10 * b - 0.05 * s * c));
        col *= 0.55;
        mirror = 0.06 + 0.80 * pow(1.0 - max(dot(-view, n), 0.0), 4.0);
        spec = 2.2;
        gloss = 260.0;
    } else if (mat == WOOD) {
        float k = floor(along / 0.09);
        float f = fract(along / 0.09);
        float s = seen(0.09, pixel);
        col *= 1.0 + s * (0.18 * (lk_hash(ivec2(int(k), 3)) - 0.5) - 0.5 * smoothstep(0.90, 0.98, f));
        col *= 0.86 + 0.28 * lk_noise(vec2(along * 8.0, up), 2.0);
    } else if (mat == BARK) {
        col *= 0.70 + 0.55 * lk_noise(vec2(along * 6.0, up), 4.0);
    } else if (mat == ROCK) {
        vec2 q = vec2(w.x + 0.8 * w.y, w.z + 0.5 * w.y);
        float a = lk_noise(q, 4.0);
        float b = lk_noise(q, 16.0);
        col *= 0.66 + 0.40 * a + 0.26 * seen(0.06, pixel) * b;
        n = normalize(n + 0.5 * vec3(a - 0.5, 0.0, b - 0.5));
    } else if (mat == CONCRETE) {
        vec2 q = abs(n.y) > 0.6 ? w.xz : vec2(along, up);
        col *= 0.82 + 0.22 * lk_noise(q, 1.0) + 0.16 * seen(0.03, pixel) * (lk_noise(q, 32.0) - 0.5);
    } else if (mat == DIRT) {
        col *= 0.74 + 0.22 * lk_noise(w.xz, 0.25) + 0.16 * lk_noise(w.xz, 2.0) + 0.26 * seen(0.03, pixel) * (lk_noise(w.xz, 32.0) - 0.5);
    }

    vec3 gn = normalize(v_normal);
    float nl = dot(n, l);
    float diff = clamp((nl + wrap) / (1.0 + wrap), 0.0, 1.0);
    float sun = 0.0;
    if (diff > 0.0) {
        sun = sun_shadow(pos, gn, clamp(dot(gn, l), 0.0, 1.0)) * lk_cloud_shade(w, l);
    }
    vec3 light = lk_sun(l);
    vec3 lit = col * (light * (diff * sun) + lk_ambient(n));
    if (mirror > 0.0) {
        vec3 r = reflect(view, n);
        r.y = abs(r.y);
        lit = mix(lit, lk_sky(r, l), mirror);
    }
    if (through > 0.0) {
        float back = max(dot(view, l), 0.0);
        lit += light * col * vec3(1.1, 1.15, 0.45) * (through * back * back * back * lk_cloud_shade(w, l));
    }
    if (spec > 0.0 && sun > 0.0) {
        vec3 h = normalize(l - view);
        lit += light * (spec * sun * pow(max(dot(n, h), 0.0), gloss));
    }
    out_color = vec4(lk_finish(lk_haze(lit, v_rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w)), 1.0);
}
