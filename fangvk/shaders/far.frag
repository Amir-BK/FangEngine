#version 450
#ifdef LOOK
#extension GL_GOOGLE_include_directive : require
#endif
// The far pass: distant terrain, ray-marched through a height map and a colour map (baked by worldlib::farmap, drawn behind the world).
// Everything is in renderer units (chunk = 10, a unit is 100 game units), with positions relative to the corner of the maps, so that the
// fog numbers are literally the scenery's. The view ray is built as sky.frag builds it; a ray that finds no ground gets the sky's
// colour, so the pass joins the sky pass without a seam. The shading is world.frag's (ambient + diffuse from the normal of the height
// field), times a soft sun shadow found by a second march towards the light, then the same linear fog. Parameters (Gpu::draw_far,
// 256 bytes, v[n].xyzw):
//   v[0]  camera forward xyz, tan(fov_x / 2)          v[1]  right xyz, tan(fov_y / 2)          v[2]  up xyz, height format (0 R16 or
//   R32, 1 two bytes of RGBA8)                         v[3]  camera xyz relative to the maps' corner, radius of the pass R
//   v[4]  map width, texel width, height span, height zero (all units)       v[5]  light xyz (unit), ambient
//   v[6]  fog rgb, fog start                           v[7]  sky top rgb, fog end               v[8]  sun glow, shadow floor, highest
//   ground, forest ramp start                          v[9]  forest ramp end, forest rgb        v[10] water rgb, height bias
//   v[11] the chunk view's square (min x, min z, max x, max z)                                  v[12] bias feather, depth switch, near, far
//   v[13] the pale rim of the water rgb (v[10] is the deep)                                     v[14] the maps' corner within the lake table's first region
// Depth: with the depth switch off (v[12].y = 0) the pass writes 0, the cleared value, so nothing changes (the scenery covers it, as it
// always did). With it on (distant trees) the pass writes the depth of the ground it found, by the formula the scenery's projection gives
// (reversed: 1 at the near plane, 0 at the far one, n (f - d) / ((f - n) d) for a point d in front of the eye), but only where that ground
// is outside the chunk view's square; inside it the chunks cover the ground and the pass writes 0 as before.
layout(set = 0, binding = 0) uniform sampler2D u_color;
layout(set = 0, binding = 1) uniform sampler2D u_height;
layout(set = 0, binding = 2) uniform Far {
    vec4 v[16];
} far;
layout(set = 0, binding = 3) uniform sampler2D u_lakes; // worldlib::farmap: the lake table, four texels a region

layout(location = 0) in vec2 v_ndc;
layout(location = 0) out vec4 out_color;

#ifdef LOOK
#include "look.glsl"
#endif

const int MAX_STEPS = 576;
const int REFINE = 7;
const int SHADOW_STEPS = 64;
const float SHADOW_SOFT = 5.0;  // the penumbra: the least clearance over the march, times this over the distance (lower is softer)
const float WRAP = 0.45;        // far from the eye the diffuse term wraps round the terminator (the faces turned from the sun fade, not flat)
const float GAP_NEAR = 30.0; // units: the far surface is lowered fully within this distance of an eye that is under it, and not at all beyond GAP_FAR
const float GAP_FAR = 300.0;
const float LAKE_REGION = 80.0; // worldgen::zones::REGION, in units
const int LAKE_REGIONS = 513;   // worldlib::farmap::LAKE_REGIONS

float g_extent;
float g_texel;
float g_span;
float g_zero;
float g_n;
bool g_packed;
vec4 g_square;
float g_bias;
float g_feather;
vec2 g_eye;
float g_gap;

float texel_height(ivec2 i) {
    int n = int(g_n);
    i = clamp(i, ivec2(0), ivec2(n - 1));
    vec4 t = texelFetch(u_height, i, 0);
    return (t.r * 65280.0 + t.g * 255.0) / 65535.0;
}

// The height of the ground at a point (units, relative to the maps' corner).
float ground(vec2 p) {
    float h;
    if (g_packed) {
        // the two bytes are filtered by hand: the sampler would blend the bytes, which is the same only if it kept every bit
        vec2 t = p / g_texel - 0.5;
        vec2 f = fract(t);
        ivec2 i = ivec2(floor(t));
        float a = mix(texel_height(i), texel_height(i + ivec2(1, 0)), f.x);
        float b = mix(texel_height(i + ivec2(0, 1)), texel_height(i + ivec2(1, 1)), f.x);
        h = mix(a, b, f.y);
    } else {
        h = textureLod(u_height, p / g_extent, 0.0).r;
    }
    h = h * g_span - g_zero;
    if (g_bias > 0.0) {
        vec2 d = max(max(g_square.xy - p, p - g_square.zw), vec2(0.0));
        h -= g_bias * (1.0 - smoothstep(0.0, g_feather, length(d)));
    }
    if (g_gap > 0.0) {
        // the eye is below this (coarser) surface: lower it round the eye, so that the view ray can leave it (see main)
        h -= g_gap * (1.0 - smoothstep(GAP_NEAR, GAP_FAR, length(p - g_eye)));
    }
    return h;
}

// One lobe (worldlib::farmap's record: offsets in main radii rm) joined on to the distance s: water.rs's smooth union.
float lobe(float s, vec2 q, vec3 b, float rm) {
    float t = length(q - (b.xy / 127.5 - 1.0) * rm) - b.z / 255.0 * rm;
    float k = 0.25 * rm;
    float h = max(k - abs(s - t), 0.0) / k;
    return min(s, t) - h * h * k * 0.25;
}

// The distance from p to the shore of the lake of its region, units, negative in the water (worldlib::farmap: the table and its records; a
// lake's water lies wholly inside its region, so there is no other to look at). Large where the region has none.
float shore_distance(vec2 p) {
    vec2 w = p + far.v[14].xy;
    ivec2 r = clamp(ivec2(floor(w / LAKE_REGION)), ivec2(0), ivec2(LAKE_REGIONS - 1));
    ivec2 at = ivec2(4 * r.x, r.y);
    vec4 b = floor(texelFetch(u_lakes, at + ivec2(1, 0), 0) * 255.0 + 0.5); // main radius (2), lobes, lobe 1 x
    int n = int(b.z);
    if (n == 0) {
        return 1.0e6;
    }
    vec4 a = floor(texelFetch(u_lakes, at, 0) * 255.0 + 0.5);                // centre x (2), y (2)
    vec4 c = floor(texelFetch(u_lakes, at + ivec2(2, 0), 0) * 255.0 + 0.5);  // lobe 1 y r, lobe 2 x y
    vec4 d = floor(texelFetch(u_lakes, at + ivec2(3, 0), 0) * 255.0 + 0.5);  // lobe 2 r, lobe 3 x y r
    float rm = (b.x + 256.0 * b.y) * 0.01;
    vec2 q = w - vec2(r) * LAKE_REGION - vec2(a.x + 256.0 * a.y, a.z + 256.0 * a.w) * 0.01;
    float s = length(q) - rm;
    s = lobe(s, q, vec3(b.w, c.x, c.y), rm);
    if (n > 2) {
        s = lobe(s, q, vec3(c.z, c.w, d.x), rm);
    }
    if (n > 3) {
        s = lobe(s, q, d.yzw, rm);
    }
    return s;
}

// How much of the pixel at p is water (x), how far from the shore it is, 0 the pale rim to 1 the deep (y), and the distance to the shore on
// land, units (z, for the look's sand); `px` the pixel's size there.
vec3 water(vec2 p, float px) {
    float s = shore_distance(p);
    return vec3(clamp(0.5 - s / clamp(px, 1.0e-3, 8.0), 0.0, 1.0), smoothstep(0.8, 6.0, -s), s);
}

// A little ground detail that the 60 m texels cannot hold: value noise, used to roughen the shading normal on slopes and to vary the colour.
float hash_cell(ivec2 i) {
    uvec2 p = uvec2(i + ivec2(32768)) * uvec2(0x27d4eb2du, 0x165667b1u);
    uint h = p.x ^ (p.y * 0x9e3779b1u);
    h ^= h >> 15;
    h *= 0x85ebca6bu;
    h ^= h >> 13;
    h *= 0xc2b2ae35u;
    h ^= h >> 16;
    return float(h & 0xffffffu) / 16777216.0;
}

float value_noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = p - i;
    f = f * f * (3.0 - 2.0 * f);
    ivec2 c = ivec2(i);
    float a = hash_cell(c);
    float b = hash_cell(c + ivec2(1, 0));
    float d = hash_cell(c + ivec2(0, 1));
    float e = hash_cell(c + ivec2(1, 1));
    return mix(mix(a, b, f.x), mix(d, e, f.x), f.y);
}

// Height detail in units (a few metres up to a few tens): three octaves of 55 m, 21 m and 8 m.
float ground_detail(vec2 p) {
    return 3.0 * value_noise(p / 18.0) + 1.4 * value_noise(p / 7.0) + 0.6 * value_noise(p / 2.7);
}

vec3 sky_colour(vec3 ray, vec3 top, vec3 horizon, vec3 light, float glow) {
    float t = clamp(ray.y / 0.55, 0.0, 1.0);
    t = t * (2.0 - t);
    vec3 col = mix(horizon, top, t);
    float g = pow(max(dot(ray, light), 0.0), 40.0) * smoothstep(-0.05, 0.12, ray.y);
    col += vec3(1.0, 0.93, 0.78) * (glow * g);
    return min(col, vec3(1.0));
}

// Soft shadow of the ground on the point p (1 lit, 0 in shadow): the least clearance over the march, the usual trick.
float sun_shadow(vec3 p, vec3 l, float hmax) {
    if (l.y < 0.01) {
        return 0.0;
    }
    float s_max = min((hmax - p.y) / l.y, 1800.0);
    float s = g_texel * 0.35;
    float res = 1.0;
    for (int i = 0; i < SHADOW_STEPS; i++) {
        if (s > s_max) {
            break;
        }
        vec3 q = p + l * s;
        float c = q.y - ground(q.xz);
        if (c < 0.0) {
            return 0.0;
        }
        res = min(res, SHADOW_SOFT * c / s);
        s += max(c * 0.8, 0.015 * s + g_texel * 0.2);
    }
    return smoothstep(0.0, 1.0, res);
}

void main() {
    vec4 v0 = far.v[0];
    vec4 v1 = far.v[1];
    vec4 v2 = far.v[2];
    vec4 v3 = far.v[3];
    vec4 v4 = far.v[4];
    vec4 v5 = far.v[5];
    vec4 v6 = far.v[6];
    vec4 v7 = far.v[7];
    vec4 v8 = far.v[8];
    vec4 v9 = far.v[9];
    vec4 v10 = far.v[10];
    g_packed = v2.w > 0.5;
    g_extent = v4.x;
    g_texel = v4.y;
    g_span = v4.z;
    g_zero = v4.w;
    g_n = g_extent / g_texel;
    g_square = far.v[11];
    g_bias = v10.w;
    g_feather = far.v[12].x;
    vec3 o = v3.xyz;
    float radius = v3.w;
    vec3 light = normalize(v5.xyz);
    float hmax = v8.z;
    g_eye = o.xz;
    g_gap = 0.0;
    g_gap = max(ground(o.xz) - o.y + 0.15, 0.0);

    vec3 ray = v0.xyz + (v_ndc.x * v0.w) * v1.xyz - (v_ndc.y * v1.w) * v2.xyz;
    ray = normalize(ray);
    float pixel = v1.w * fwidth(v_ndc.y); // the angle of a pixel
#ifdef LOOK
    vec3 at = far.v[13].xyz; // the eye's place in the world
    vec3 raw = lk_sky_full(ray, light, at);
    vec3 sky = lk_finish(raw);
    float sky_alpha = 1.0 - smoothstep(2.5, 8.0, raw.g); // below 1 glows, as in sky.frag
#else
    vec3 sky = sky_colour(ray, v7.rgb, v6.rgb, light, v8.x);
    float sky_alpha = 1.0;
#endif

    float horiz = max(length(ray.xz), 1.0e-4);
    float t_max = radius / horiz;
    float t = 0.0;
    gl_FragDepth = 0.0;
    if (o.y > hmax) {
        if (ray.y >= 0.0) {
            out_color = vec4(sky, sky_alpha);
            return;
        }
        t = (o.y - hmax) / (-ray.y);
    }
    float t_prev = t;
    bool above = false;
    bool hit = false;
    for (int i = 0; i < MAX_STEPS; i++) {
        if (t > t_max) {
            break;
        }
        vec3 p = o + ray * t;
        if (p.y > hmax && ray.y > 0.0) {
            break;
        }
        float c = p.y - ground(p.xz);
        float floor_step = 0.016 * t + 0.05;
        if (c < 0.0) {
            if (above) {
                hit = true;
                break;
            }
            // the eye is under the far surface (it is a little coarser than the chunks): march on until it is above
            t_prev = t;
            t += floor_step;
            continue;
        }
        above = true;
        t_prev = t;
        t += max(c * 0.6, floor_step);
    }
    if (!hit) {
        out_color = vec4(sky, sky_alpha);
        return;
    }
    float a = t_prev;
    float b = t;
    for (int k = 0; k < REFINE; k++) {
        float m = 0.5 * (a + b);
        vec3 q = o + ray * m;
        if (q.y < ground(q.xz)) {
            b = m;
        } else {
            a = m;
        }
    }
    t = 0.5 * (a + b);
    vec3 p = o + ray * t;

    // depth of the ground found (see the top): only outside the chunk view's square
    vec4 v12 = far.v[12];
    if (v12.y > 0.5) {
        bool inside = p.x >= g_square.x - 1.0 && p.x <= g_square.z + 1.0 && p.z >= g_square.y - 1.0 && p.z <= g_square.w + 1.0;
        float d = t * dot(ray, v0.xyz);
        if (!inside && d > v12.z) {
            gl_FragDepth = clamp(v12.z * (v12.w - d) / ((v12.w - v12.z) * d), 0.0, 1.0);
        }
    }

    // the surface: normal from the height field, colour from the colour map
    float e = 0.6 * g_texel;
    float hx = ground(p.xz + vec2(e, 0.0)) - ground(p.xz - vec2(e, 0.0));
    float hz = ground(p.xz + vec2(0.0, e)) - ground(p.xz - vec2(0.0, e));
    vec3 n = normalize(vec3(-hx, 2.0 * e, -hz));
    vec4 tex = textureLod(u_color, p.xz / g_extent, 0.0);
    vec3 col = tex.rgb;
    // forest: tinted in with distance (the chunks beyond the detail radius have no trees, so near the join the ground is bare)
    float ramp = smoothstep(v8.w, v9.x, t);
    // the trees thin out on high and steep ground (scatter.rs: none above 190 m or steeper than 40%), and so does the tint
    float steep = clamp(length(n.xz) / max(n.y, 0.05), 0.0, 1.0);
    float keep = (1.0 - smoothstep(30.0, 63.0, ground(p.xz))) * (1.0 - smoothstep(0.15, 0.4, steep));
    col = mix(col, v9.yzw, tex.a * ramp * 0.55 * keep);
    // water: flat, deep with a pale rim, as the chunks colour it
    vec3 lake = water(p.xz, t * pixel);
    float wet = lake.x;
#ifndef LOOK
// (in the look the water is put in by its own light below, and v[13] holds the eye and the time)
    col = mix(col, mix(far.v[13].rgb, v10.rgb, lake.y), wet);
#endif
    n = normalize(mix(n, vec3(0.0, 1.0, 0.0), wet));
    // detail the texels cannot hold: roughens the shading normal (more where the ground is steep) and varies the colour a little, less
    // and less with distance (it is far smaller than a pixel beyond a few kilometres)
    float dfade = 1.0 - smoothstep(600.0, 2800.0, t);
    float rough = (0.12 + smoothstep(0.06, 0.35, steep)) * dfade * (1.0 - wet);
    vec2 q = p.xz;
    float gdx = ground_detail(q + vec2(0.7, 0.0)) - ground_detail(q - vec2(0.7, 0.0));
    float gdz = ground_detail(q + vec2(0.0, 0.7)) - ground_detail(q - vec2(0.0, 0.7));
    n = normalize(n + vec3(-gdx, 0.0, -gdz) * (rough / 1.4));
    col *= 1.0 + (value_noise(q / 9.0) - 0.5) * 0.2 * dfade * (1.0 - wet);

    float ambient = v5.w;
    float wrap = WRAP * ramp * (1.0 - wet); // not on water: the chunks' water is as flat and lit straight
    float diff = clamp((dot(n, light) + wrap) / (1.0 + wrap), 0.0, 1.0);
    float lit = min(ambient + (1.0 - ambient) * diff, 1.0);
    // the sun's shadow, faded in beyond the chunk view (the chunks cast none and receive none, so near the join it would only make a step)
    float sh = 1.0;
    if (ramp > 0.0) {
        sh = mix(1.0, sun_shadow(p + n * (g_texel * 0.1), light, hmax), ramp);
    }
#ifdef LOOK
    // the ground's own pattern as look.frag has it, as far as it shows at this distance, and the same light
    vec3 w = at + (p - o);
    float clouds = lk_cloud_shade(w, light);
    vec3 lcol = lk_ground(lk_linear(col), w.xz, length(p - o) / 700.0) * (lk_sun(light) * (diff * sh * clouds) + lk_ambient(n));
    // the wet sand round the water, as the chunks have it
    float sand = (1.0 - smoothstep(0.3, 1.4, lake.z)) * (1.0 - wet);
    if (sand > 0.0) {
        lcol = mix(lcol, lk_water_bed(w.xz, t * pixel / max(-ray.y, 0.05)) * (lk_sun(light) * (diff * sh * clouds) + lk_ambient(n)), sand);
    }
    if (wet > 0.0) {
        // the chunks' water (look.glsl), with every ripple too small to see
        vec3 up = vec3(0.0, 1.0, 0.0);
        lcol = mix(lcol, lk_water_light(lk_water_albedo(0.3 + 0.7 * lake.y), up, ray, light, sh * clouds, w, 1.0), wet);
    }
    col = lk_finish(lk_haze(lcol, p - o, light, v6.w, v7.w));
    col = mix(col, sky, smoothstep(0.9 * radius, radius, length((p - o).xz)));
    out_color = vec4(col, 1.0);
    return;
#endif
    lit *= mix(v8.y, 1.0, sh);
    col *= lit;

    // the scenery's fog
    float f = clamp((t - v6.w) / max(v7.w - v6.w, 1.0e-4), 0.0, 1.0);
    col = mix(col, v6.rgb, f);
    // and into the sky over the last tenth of the radius, so that the edge of the maps never shows
    float edge = length((p - o).xz);
    col = mix(col, sky, smoothstep(0.9 * radius, radius, edge));
    out_color = vec4(min(col, vec3(1.0)), 1.0);
}
