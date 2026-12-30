// look.glsl - what the shaders of the richer look share (FANG_VK_LOOK=1): the light of the sun and the sky, the sky itself with its clouds,
// the haze, the tone curve, and noise that is a function of the place in the world. Included by look.frag, and by sky.frag and far.frag
// when they are compiled with LOOK, so that the scenery, the distant ground and the sky agree at every seam.
//
// Colours: the vertex colours are sRGB; the light is worked out in linear light and lk_finish brings it back.
// Places: renderer units (3 m each) in a frame that repeats every 4096 units. The noise repeats with it, so nothing jumps when the
// renderer's origin moves.

// The look's set: set 0 of its own shaders (look.frag, sky.frag), set 1 where a pass has another set 0 (far.frag, cloud.frag).
#ifndef LK_SET
#define LK_SET 1
#endif
#include "look_block.glsl"
// What those clouds do to the light, seen on the plane of their base; one period of their field (clouds.rs, cloud.frag with SHADOW):
// r how much of the sun they take, g how much of the sky they hide from straight below.
layout(set = LK_SET, binding = 3) uniform sampler2D u_vol;
layout(set = LK_SET, binding = 4) uniform sampler2D u_waves;
layout(set = LK_SET, binding = 5) uniform sampler2D u_trample;
layout(set = LK_SET, binding = 6) uniform sampler2D u_snow;
const float LK_VOL_PERIOD = 7680.0;

float lk_hash(ivec2 i) {
    uvec2 p = uvec2(i) * uvec2(0x27d4eb2du, 0x165667b1u);
    uint h = p.x ^ (p.y * 0x9e3779b1u);
    h ^= h >> 15;
    h *= 0x85ebca6bu;
    h ^= h >> 13;
    h *= 0xc2b2ae35u;
    h ^= h >> 16;
    return float(h & 0xffffffu) / 16777216.0;
}

// Value noise with `freq` cells to a unit; freq has to be a power of two (1/1024 to 128), so that the cells fit the frame's period.
float lk_noise(vec2 p, float freq) {
    vec2 q = p * freq;
    vec2 i = floor(q);
    vec2 f = q - i;
    f = f * f * (3.0 - 2.0 * f);
    ivec2 m = ivec2(int(4096.0 * freq) - 1);
    ivec2 c = ivec2(i) & m;
    ivec2 d = (c + ivec2(1)) & m;
    float a = mix(lk_hash(c), lk_hash(ivec2(d.x, c.y)), f.x);
    float b = mix(lk_hash(ivec2(c.x, d.y)), lk_hash(d), f.x);
    return mix(a, b, f.y);
}

vec3 lk_linear(vec3 c) {
    return c * (c * (c * 0.305306011 + 0.682171111) + 0.012522878);
}

#ifndef LK_TIME
// The sun's light by its height: white high up, golden near the horizon.
vec3 lk_sun(vec3 l) {
    float h = smoothstep(0.02, 0.75, l.y);
    return mix(vec3(1.0, 0.62, 0.34), vec3(1.0, 0.93, 0.82), h) * mix(1.9, 3.3, h);
}

// The light of the sky and of the ground around, from the direction the surface faces.
vec3 lk_ambient(vec3 n) {
    vec3 sky = vec3(0.50, 0.68, 1.00) * 0.82;
    vec3 side = vec3(0.60, 0.64, 0.70) * 0.55;
    vec3 below = vec3(0.34, 0.30, 0.22) * 0.55;
    return n.y > 0.0 ? mix(side, sky, n.y) : mix(side, below, -n.y);
}

// The light in a room by day: what comes in at the windows and goes round between the walls, a little warm, brightest on the ceiling
// (which the floor lights) and different on walls that meet, so that corners show.
vec3 lk_room(vec3 n) {
    float side = 0.74 + 0.16 * abs(n.x) + 0.05 * n.z;
    float k = n.y > 0.0 ? mix(side, 0.92, n.y) : mix(side, 1.02, -n.y);
    return vec3(1.00, 0.94, 0.85) * k;
}

// The sky without clouds, in linear light.
vec3 lk_sky(vec3 ray, vec3 l) {
    float y = max(ray.y, 0.0);
    float d = max(dot(ray, l), 0.0);
    vec3 top = vec3(0.105, 0.265, 0.70);
    vec3 low = vec3(0.56, 0.71, 0.90);
    vec3 col = mix(low, top, 1.0 - exp(-3.2 * y));
    // the haze round the sun, wide and warm near the horizon
    vec3 warm = lk_sun(l);
    float hz = exp(-5.0 * y);
    col += warm * (0.10 * pow(d, 6.0) * hz + 0.07 * pow(d, 32.0));
    return col;
}
#else
#include "night.glsl"
#include "weather.glsl"
#endif

// The flat clouds cover more of the sky in bad weather: what is added to their field. A branch, so that without weather the sums round as ever.
#ifdef LK_TIME
float lk_thick(float field) {
    if (day.air.w > 0.0) {
        return field + 0.42 * day.air.w;
    }
    return field;
}
#else
#define lk_thick(field) field
#endif

const float LK_CLOUD_H = 500.0; // units: 1,500 m

float lk_cloud_field(vec2 p) {
    float n = 0.50 * lk_noise(p, 1.0 / 512.0) + 0.27 * lk_noise(p + 37.0, 1.0 / 256.0) + 0.14 * lk_noise(p + 91.0, 1.0 / 128.0) + 0.09 * lk_noise(p + 13.0, 1.0 / 32.0);
    return n;
}

#ifndef LK_TIME
// The sky with the sun's disc and a layer of fair-weather clouds. `at` is the eye's place in the world.
vec3 lk_sky_full(vec3 ray, vec3 l, vec3 at) {
    vec3 col = lk_sky(ray, l);
    float d = dot(ray, l);
    col += lk_sun(l) * (6.0 * smoothstep(0.99985, 0.99995, d) + 0.25 * pow(max(d, 0.0), 400.0));
    float rise = LK_CLOUD_H - at.y;
    if (lk.vol.w <= 0.0 && ray.y > 0.015 && rise > 1.0) {
        vec2 p = at.xz + ray.xz * (rise / ray.y);
        float n = lk_cloud_field(p);
        float a = smoothstep(0.52, 0.70, n);
        // lit from the sun's side: the field a little way towards the sun tells how much cloud is in between
        float m = lk_cloud_field(p + l.xz * 60.0);
        float bright = clamp(0.80 + 2.2 * (n - m), 0.45, 1.15);
        vec3 c = mix(vec3(0.62, 0.68, 0.78), vec3(1.0, 0.97, 0.92) * 1.25, bright) + lk_sun(l) * 0.12 * pow(max(d, 0.0), 8.0);
        a *= smoothstep(0.015, 0.16, ray.y) * 0.92;
        col = mix(col, c, a);
    }
    return col;
}
#else
#include "night_sky.glsl"
#endif

// How much of the sun the clouds let through to a point of the ground.
float lk_cloud_shade(vec3 at, vec3 l) {
    if (lk.vol.w > 0.0) {
        // along the light to the clouds' base; a mountain among them stands above most of their shade; a low light passes under them
        vec2 q = at.xz + lk.vol.xy + l.xz * ((lk.vol.z - at.y) / max(l.y, 0.08));
        float taken = textureLod(u_vol, fract(q / LK_VOL_PERIOD), 0.0).r;
        return 1.0 - 0.78 * taken * smoothstep(0.02, 0.14, l.y) * (1.0 - smoothstep(lk.vol.z, lk.vol.z + 200.0, at.y));
    }
    vec2 p = at.xz + l.xz * ((LK_CLOUD_H - at.y) / max(l.y, 0.15));
#ifdef LK_TIME
    if (day.air.w > 0.0) {
        return 1.0 - 0.55 * smoothstep(0.54, 0.72, lk_thick(lk_cloud_field(p)));
    }
#endif
    return 1.0 - 0.55 * smoothstep(0.54, 0.72, lk_cloud_field(p));
}

// The haze between the eye and a point `rel` away: a blue veil that grows slowly with distance, and the edge of the view
// (start to end, as the plain look has it), both in the colour of the sky at the horizon that way.
float lk_haze_share(float dist, float start, float end) {
    float edge = clamp((dist - start) / max(end - start, 1.0e-4), 0.0, 1.0);
    float veil = 0.55 * (1.0 - exp(-dist / 5200.0));
    return max(edge * edge * (3.0 - 2.0 * edge), veil);
}

vec3 lk_haze(vec3 col, vec3 rel, vec3 l, float start, float end) {
    float dist = length(rel);
    vec3 dir = rel / max(dist, 1.0e-4);
#ifdef LK_TIME
    // the air thins with the height (by e in 1,300 m), and takes blue sooner than red: far hills turn blue, and from high up the ground is clear
    float edge = clamp((dist - start) / max(end - start, 1.0e-4), 0.0, 1.0);
    vec3 veil = 0.62 * (1.0 - exp(-lk_air_path(dir.y, dist) * vec3(0.72, 1.0, 1.42) / 4300.0));
    vec3 share = max(vec3(edge * edge * (3.0 - 2.0 * edge)), veil);
    if (day.haze.x > 0.0) {
        share += (1.0 - share) * wx_haze(dir, dist);
    }
    return wx_misted(mix(col, lk_sky(lk_air_way(dir), l), share), dir, dist, l);
#else
    return mix(col, lk_sky(normalize(vec3(dir.x, 0.0, dir.z)), l), lk_haze_share(dist, start, end));
#endif
}

// The world's own greens are the plain look's, bright and a little blue; in real light grass and leaves are darker and yellower.
vec3 lk_green(vec3 c) {
    float g = clamp((c.g - max(c.r, c.b)) / max(c.g, 1.0e-3) * 3.0, 0.0, 1.0);
    return mix(c, c * vec3(0.80, 0.60, 0.42), g);
}

// The ground's colour (linear) with its wide patches, for the chunks and for the distant ground alike, so that no ring shows where one
// takes over from the other. A patch smaller than a few pixels (`pixel` units each) becomes its average.
vec3 lk_ground(vec3 c, vec2 p, float pixel) {
    float green = clamp((c.g - max(c.r, c.b)) * 14.0, 0.0, 1.0);
    c = lk_green(c);
    vec2 w = p + (vec2(lk_noise(p + 13.0, 0.125), lk_noise(p + 29.0, 0.125)) - 0.5) * 1.6;
    float a = mix(0.5, lk_noise(mat2(2.0, 1.0, -1.0, 2.0) * w, 0.0625), clamp(1.6 - 0.4 * pixel, 0.0, 1.0));
    float b = mix(0.5, lk_noise(mat2(1.0, -2.0, 2.0, 1.0) * w + 5.0, 0.25), clamp(1.6 - 1.6 * pixel, 0.0, 1.0));
    c *= 0.80 + 0.22 * a + 0.18 * b;
    return mix(c, c * vec3(1.14, 1.02, 0.66), green * 0.45 * (0.6 * b + 0.4 * a));
}

// Schlick Fresnel approximation.
float lk_fresnel(float cos_t, float f0) {
    float m = clamp(1.0 - cos_t, 0.0, 1.0);
    float m2 = m * m;
    return f0 + (1.0 - f0) * (m2 * m2 * m);
}

// Compact energy-conserving GGX direct specular (returns scalar BRDF * NdotL).
float lk_ggx(vec3 n, vec3 v, vec3 l, float rough, float f0) {
    float nl = max(dot(n, l), 0.0);
    float nv = max(dot(n, v), 1.0e-4);
    if (nl <= 0.0) {
        return 0.0;
    }
    vec3 h = normalize(l + v);
    float nh = max(dot(n, h), 0.0);
    float vh = max(dot(v, h), 0.0);
    float r = clamp(rough, 0.045, 1.0);
    float a = r * r;
    float a2 = a * a;
    float denom = nh * nh * (a2 - 1.0) + 1.0;
    float D = a2 / (3.14159265 * denom * denom + 1.0e-5);
    float k = (r + 1.0);
    k = (k * k) * 0.125;
    float G = (nl / (nl * (1.0 - k) + k)) * (nv / (nv * (1.0 - k) + k));
    float F = lk_fresnel(vh, f0);
    return (D * G * F) / max(4.0 * nv, 1.0e-4);
}

// Roughness-aware analytical sky/ground or indoor room reflection (linear HDR).
vec3 lk_env_rough(vec3 view, vec3 n, vec3 l, vec3 around, float rough, bool indoor) {
    vec3 r = reflect(view, n);
    if (indoor) {
        return around * (0.55 + 0.35 * smoothstep(-0.5, 0.35, r.y) + 0.10 * abs(r.x));
    }
    vec3 sky_dir = vec3(r.x, max(r.y, 0.01), r.z);
    vec3 sky = lk_sky(sky_dir, l);
    vec3 ground = vec3(0.11, 0.105, 0.09) * (lk_sun(l) * (max(l.y, 0.0) * 0.32) + lk_ambient(vec3(0.0, 1.0, 0.0)));
    vec3 sharp = mix(ground, sky, smoothstep(-0.22, 0.08, r.y));
    return mix(sharp, around, smoothstep(0.08, 0.85, rough));
}

// Exposure, a filmic curve and back to sRGB.
vec3 lk_finish(vec3 c) {
#ifndef LK_TIME
    c *= 0.47;
#else
    // by night the eye sees little colour in what is dim, and what it sees is blue; lamp-lit things keep theirs
    float lum = dot(c, vec3(0.30, 0.59, 0.11));
    c = mix(c, lum * vec3(0.72, 0.98, 1.50), 0.62 * day.sun.w * (1.0 - smoothstep(0.05, 0.45, lum)));
    c *= day.zenith.w;
#endif
    c = clamp((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14), 0.0, 1.0);
    return max(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, vec3(0.0));
}

// ---- WATER: shared by look.frag and far.frag, so that the far lakes and the near ones are one water. ----

// The colour of the water by itself (linear, a surface's albedo): t 0 at the pale rim, 1 where it is deep.
// Temperate coastal olive-teal shallows deepening to North Atlantic slate-blue.
vec3 lk_water_albedo(float t) {
    return mix(lk_linear(vec3(0.22, 0.35, 0.32)), lk_linear(vec3(0.07, 0.17, 0.26)), t) * 0.78;
}

// The bed at the water's edge and under the shallows: wet sand with a few darker stones (linear). The wet ground beside the water is
// drawn in this colour too, so that no line shows where one stops and the other starts.
// The colour of water far off, `shore` units inside its shore, and by day with the bright rim of an island's water (`rim`). far.frag and water.frag
// both take it from here: where the chunks end one goes over into the other, across the middle of a lake too, and any difference is a line there.
vec3 lk_water_far(float shore, bool rim, vec3 l) {
    vec3 c = lk_water_albedo(0.25 + 0.75 * smoothstep(0.8, 6.5, shore));
    return rim ? mix(c, vec3(0.10, 0.23, 0.20) * 0.72, (1.0 - smoothstep(0.2, 5.0, shore)) * smoothstep(0.02, 0.25, l.y)) : c;
}

vec3 lk_water_bed(vec2 p, float pixel) {
    float a = lk_noise(p + 3.0, 1.0);
    float b = mix(0.5, lk_noise(p + 7.0, 16.0), clamp(1.6 - 3.2 * pixel * 16.0, 0.0, 1.0));
    vec3 c = lk_linear(vec3(0.65, 0.59, 0.45));
    return c * (0.70 + 0.40 * a + 0.45 * (b - 0.5));
}

// Dark olive-brown river cobbles, pebbles, and silt variation (linear), distinct from beach sand.
vec3 lk_river_bed(vec2 p, float pixel) {
    float a = lk_noise(p + 11.0, 0.5);
    float b = mix(0.5, lk_noise(p + 23.0, 8.0), clamp(1.6 - 3.2 * pixel * 8.0, 0.0, 1.0));
    float stone = smoothstep(0.42, 0.78, mix(0.5, lk_noise(p + 5.0, 16.0), clamp(1.6 - 3.2 * pixel * 16.0, 0.0, 1.0)));
    vec3 silt = lk_linear(vec3(0.26, 0.24, 0.17));
    vec3 rock = lk_linear(vec3(0.36, 0.35, 0.30));
    return mix(silt, rock, 0.45 * stone) * (0.72 + 0.38 * a + 0.30 * (b - 0.5));
}

// Subtle dark olive kelp/seagrass patches and mineral variation on shallow coastal sea beds.
vec3 lk_sea_bed_tint(vec2 p) {
    float kelp = smoothstep(0.48, 0.78, lk_noise(p + 41.0, 0.0625) * 0.65 + lk_noise(p + 13.0, 0.25) * 0.35);
    float sandbar = smoothstep(0.35, 0.75, lk_noise(p + 73.0, 0.03125));
    vec3 base = mix(vec3(0.92, 0.96, 0.90), vec3(1.06, 1.02, 0.90), sandbar);
    return mix(base, vec3(0.42, 0.52, 0.36), kelp * 0.65);
}

// Value noise and its slope for each cell of the lattice: x the value, yz the slope. Repeats as lk_noise does.
vec3 lk_noised(vec2 p, float freq) {
    vec2 q = p * freq;
    vec2 i = floor(q);
    vec2 f = q - i;
    vec2 u = f * f * (3.0 - 2.0 * f);
    vec2 du = 6.0 * f * (1.0 - f);
    ivec2 m = ivec2(int(4096.0 * freq) - 1);
    ivec2 c = ivec2(i) & m;
    ivec2 d = (c + ivec2(1)) & m;
    float h00 = lk_hash(c);
    float h10 = lk_hash(ivec2(d.x, c.y));
    float h01 = lk_hash(ivec2(c.x, d.y));
    float h11 = lk_hash(d);
    float k = h00 - h10 - h01 + h11;
    return vec3(h00 + (h10 - h00) * u.x + (h01 - h00) * u.y + k * u.x * u.y, du * vec2(h10 - h00 + k * u.y, h01 - h00 + k * u.x));
}

// One layer of ripples: the slope it gives the surface. `turn` has whole numbers only (it turns and shrinks the lattice and keeps the
// 4096 period), `drift` is in sixteenths (see Gpu::look_time). A layer whose cells near a few pixels fades out and is counted in `lost`.
vec2 lk_ripple(vec2 p, mat2 turn, float freq, vec2 drift, float t, float amp, float pixel, inout float lost) {
    float size = length(turn[0]);
    float shown = clamp(0.25 / (freq * size * pixel) - 0.5, 0.0, 1.0);
    lost += 0.25 * (1.0 - shown);
    if (shown <= 0.0) {
        return vec2(0.0);
    }
    vec3 n = lk_noised(turn * p + drift * t, freq);
    return (n.yz * turn) / size * (amp * shown);
}

// Startup-baked 128x128 directional FFT wind-wave spectrum (130x130 with 1-texel periodic border): rg = slope, b = crest height.
vec3 lk_wave_fft(vec2 uv) {
    return textureLod(u_waves, (fract(uv) * 128.0 + 1.0) / 130.0, 0.0).rgb;
}

// The normal of wind-ruffled water at p: two scrolling directional FFT wave lookups (4096-unit and 65536-second periodic).
// `lost` (0 to 1) is how much of them is too small to see here: the sun's reflection is widened by it.
vec3 lk_water_normal(vec2 p, float t, float pixel, out float lost) {
    float wind = 0.45 + 1.15 * smoothstep(0.25, 0.75, lk_noise(p + vec2(0.125, 0.0625) * t, 0.0625));
    float s1 = clamp(0.45 / max(pixel, 1.0e-4) - 0.35, 0.0, 1.0);
    float s2 = clamp(0.20 / max(pixel, 1.0e-4) - 0.35, 0.0, 1.0);
    lost = 1.0 - (0.65 * s1 + 0.35 * s2);
    vec2 g = vec2(0.0);
    if (s1 > 0.0) {
        vec3 w1 = lk_wave_fft(p * 0.0625 + vec2(0.0625, -0.09375) * t);
        g += (w1.rg * 2.0 - 1.0) * (0.34 * s1);
    }
    if (s2 > 0.0) {
        const mat2 WROT = mat2(2.0, 1.0, -1.0, 2.0);
        vec3 w2 = lk_wave_fft(WROT * p * 0.0625 + vec2(-0.046875, 0.078125) * t);
        g += ((w2.rg * 2.0 - 1.0) * WROT) * (0.16 * s2 / 2.236);
    }
    g *= wind;
    return normalize(vec3(-g.x, 1.0, -g.y));
}

// Normalized wave crest height from the FFT wave map (about -2..2), blending primary and cross-fetch.
float lk_wave_crest(vec2 p, float t) {
    float c1 = (lk_wave_fft(p * 0.0625 + vec2(0.0625, -0.09375) * t).b - 0.5) * 5.2;
    const mat2 WROT = mat2(2.0, 1.0, -1.0, 2.0);
    float c2 = (lk_wave_fft(WROT * p * 0.0625 + vec2(-0.046875, 0.078125) * t).b - 0.5) * 2.2;
    return c1 * 0.72 + c2;
}

// The sky as the water mirrors it: the sky of lk_sky with the clouds, which are what shows the water to be a mirror.
vec3 lk_water_sky(vec3 r, vec3 l, vec3 at) {
    vec3 col = lk_sky(r, l);
#ifdef LK_TIME
    if (day.moon.w > 0.0 && r.y > 0.02) {
        vec3 s = lk_among_stars(r);
        float off = dot(s, vec3(-0.8677, -0.1981, 0.4560));
        float heart = dot(s, vec3(-0.0550, -0.8734, -0.4839));
        float wide = mix(0.08, 0.17, smoothstep(0.0, 1.0, heart));
        float way = exp(-off * off / (wide * wide)) * (0.30 + 0.70 * smoothstep(-0.4, 1.0, heart));
        vec3 night_ref = vec3(0.0);
        if (way > 0.02) {
            float cl = 0.65 * lk_noise3(s * 6.0 + 40.0) + 0.35 * lk_noise3(s * 15.0 + 80.0);
            night_ref += mix(vec3(0.075, 0.095, 0.155), vec3(0.170, 0.150, 0.155), smoothstep(0.2, 1.0, heart)) * ((way - 0.02) * (0.14 + 1.4 * cl * cl));
        }
        for (int i = 0; i < LK_STARS; i++) {
            vec3 to = r - day.star[i].xyz;
            float d2 = dot(to, to);
            if (d2 < 3.6e-5) {
                float w = day.star[i].w;
                vec3 tint = w >= 4.0 ? vec3(0.70, 0.84, 1.15) : w >= 2.0 ? vec3(1.15, 0.72, 0.48) : vec3(1.0, 0.96, 0.90);
                float b = w >= 4.0 ? w - 4.0 : w >= 2.0 ? w - 2.0 : w;
                float sr = sqrt(d2) / (0.0022 + 0.0018 * b);
                night_ref += tint * (smoothstep(1.0, 0.25, sr) * (0.40 + 1.8 * b));
            }
        }
        night_ref += lk_faint_stars(s, 170.0, 0.6 * way, r.y) * 0.75;
        col += night_ref * (day.moon.w * smoothstep(0.02, 0.22, r.y) * (1.0 - 0.35 * day.heaven.y * day.amb_side.w));
    }
#endif
    float a;
    if (lk.vol.w > 0.0) {
        vec2 q = at.xz + lk.vol.xy + r.xz * ((lk.vol.z - at.y) / max(r.y, 0.02));
        a = textureLod(u_vol, fract(q / LK_VOL_PERIOD), 0.0).g * smoothstep(0.015, 0.16, r.y) * 0.92;
    } else {
        vec2 p = at.xz + r.xz * ((LK_CLOUD_H - at.y) / max(r.y, 0.02));
        a = smoothstep(0.52, 0.70, lk_thick(lk_cloud_field(p))) * smoothstep(0.015, 0.16, r.y) * 0.92;
    }
#ifndef LK_TIME
    return mix(col, vec3(1.0, 0.97, 0.92) * 1.05, a);
#else
    return mix(col, lk_cloud_colour(0.85), a);
#endif
}

// ---- the see-through water of the sea (lk.origin.w above 0; docs/design/water.md). Depths and paths are game units (3 cm). ----

const float LK_SEA_Y = -0.015; // the still level of the sea, renderer units

// How much of a light is left after `path` units of water: richer temperate coastal extinction (red first, then green/blue).
vec3 lk_water_through(float path) {
    return exp(vec3(-0.022, -0.0095, -0.0090) * path);
}

// Freshwater (river and lake) extinction, modulated by turbidity (0 clear creek .. 1 silty rapids/plunge pool).
vec3 lk_fresh_through(float path, float turbid) {
    return exp(vec3(-0.028, -0.016, -0.024) * path * (1.0 + 0.85 * turbid));
}

// Freshwater scatter albedo: mossy olive-amber shallows -> dark pine-slate depth, warmed by suspended silt when turbid.
vec3 lk_fresh_albedo(float t, float turbid) {
    vec3 base = mix(lk_linear(vec3(0.22, 0.29, 0.20)), lk_linear(vec3(0.08, 0.15, 0.13)), t);
    return mix(base, lk_linear(vec3(0.28, 0.26, 0.18)), turbid * 0.55) * 0.78;
}

// Animated shallow-water caustics: two scrolling ridge-noise nets, band-limited by pixel size and depth (game units).
float lk_caustics(vec2 p, float t, float depth, float pixel) {
    float fade = smoothstep(2.0, 22.0, depth) * (1.0 - smoothstep(100.0, 280.0, depth)) * clamp(1.6 - 3.2 * pixel * 2.0, 0.0, 1.0);
    if (fade <= 0.0) {
        return 0.0;
    }
    float a = 1.0 - abs(2.0 * lk_noise(mat2(2.0, 1.0, -1.0, 2.0) * p + vec2(0.1875, -0.125) * t, 0.5) - 1.0);
    float b = 1.0 - abs(2.0 * lk_noise(mat2(1.0, -2.0, 2.0, 1.0) * p + vec2(-0.125, 0.1875) * t + 7.0, 0.5) - 1.0);
    float a3 = a * a * a;
    float b3 = b * b * b;
    return fade * clamp(a3 * b3 * 2.2 + 0.18 * (a3 + b3), 0.0, 1.2);
}

// What is seen of something `depth` units under the still level: its own light `seen` (linear) after the way down to it and up to
// the eye (`down` is how steeply one looks), and what the water itself sends on that way, `light` being what falls on the surface.
vec3 lk_water_under(vec3 seen, float depth, float down, vec3 light) {
    vec3 through = lk_water_through(depth * (1.0 + 0.8 / max(down, 0.32)));
    vec3 own = mix(lk_water_albedo(0.0), lk_water_albedo(1.0), smoothstep(10.0, 220.0, depth));
    return seen * through + own * light * (1.0 - through);
}

// The share of the sky a water surface mirrors. Unresolved ripples keep a flat lake from being a perfect mirror at a low angle.
float lk_water_fresnel(vec3 n, vec3 view, float lost) {
    float c = max(dot(-view, n), 0.0);
    return 0.03 + (0.90 - 0.30 * lost) * pow(1.0 - c, 5.0);
}

// The sun's glitter on water, linear light.
vec3 lk_water_glint(vec3 n, vec3 view, vec3 l, float sun, float lost) {
    vec3 h = normalize(l - view);
    float gloss = mix(1500.0, 110.0, lost);
    float f = 0.02 + 0.98 * pow(1.0 - max(dot(-view, h), 0.0), 5.0);
    float nh = max(dot(n, h), 0.0);
    float spark = (1.0 - lost) * pow(nh, 2600.0) * 1.8;
    return lk_sun(l) * (sun * f * ((gloss + 8.0) * mix(0.016, 0.045, lost) * pow(nh, gloss) + spark));
}

// The light of a water surface at `at` seen along `view`: the colour from below, the sky's reflection by the angle, and the sun's
// glitter. `sun` is how much of the sun reaches it.
vec3 lk_water_light(vec3 albedo, vec3 n, vec3 view, vec3 l, float sun, vec3 at, float lost) {
    vec3 light = lk_sun(l);
    vec3 col = albedo * (light * (max(dot(n, l), 0.0) * sun) + lk_ambient(n));
    vec3 r = reflect(view, n);
    r.y = abs(r.y);
    col = mix(col, lk_water_sky(r, l, at), lk_water_fresnel(n, view, lost));
    if (sun > 0.0) {
        col += lk_water_glint(n, view, l, sun, lost);
    }
    return col;
}
