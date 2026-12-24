#version 450
#ifdef LOOK
#extension GL_GOOGLE_include_directive : require
#endif
// The far pass: distant terrain, ray-marched through a height map and a colour map (baked by worldlib::farmap, drawn behind the world).
// Everything is in renderer units (chunk = 10, a unit is 100 game units), with positions relative to the corner of the maps, so that the
// fog numbers are literally the scenery's. The view ray is built as sky.frag builds it; a ray that finds no ground gets the sky's
// colour, so the pass joins the sky pass without a seam. The shading is world.frag's (ambient + diffuse from the normal of the height
// field), times a soft sun shadow found by a second march towards the light, then the same linear fog. Parameters (Gpu::draw_far,
// 512 bytes, v[n].xyzw):
//   v[0]  camera forward xyz, tan(fov_x / 2)          v[1]  right xyz, tan(fov_y / 2)          v[2]  up xyz, height format (0 R16 or
//   R32, 1 two bytes of RGBA8)                         v[3]  camera xyz relative to the maps' corner, radius of the pass R
//   v[4]  map width, texel width, height span, height zero (all units)       v[5]  light xyz (unit), ambient
//   v[6]  fog rgb, fog start                           v[7]  sky top rgb, fog end               v[8]  sun glow, shadow floor, highest
//   ground, forest ramp start                          v[9]  forest ramp end, forest rgb        v[10] water rgb, height bias
//   v[11] the chunk view's square (min x, min z, max x, max z)                                  v[12] bias feather, depth switch, near, far
//   v[13] the pale rim of the water rgb (v[10] is the deep), the stand-in trees' radius (0: none)
//   v[14] the maps' corner within the lake table's first region (xy; x below 0: the table is a field, field_distance) and in the world (zw)
//   v[15] the mean grass colour the colour map holds (sRGB), the seed's offsets of the ground noise (grass + 1000 * cover)
//   v[16] island land radius in renderer units (0: off), shoreline wobble, beach width, the size of the bays (worldgen::island::main_scale)
//   v[17] island coastline harmonic phases (radians)
//   v[18]..v[29] six small islands, two each: the middle (xy, world units) and the reach of the shore (z, 0: none); in v[18].w 1 if the mountains'
//         rock is laid pixel by pixel (function mountain); the phases of its
//         second and third harmonic as unit vectors (worldgen::island::islet_dist)
//   v[30] the fine height map of the mountains (worldlib::fardetail): its corner relative to the maps' corner (xy), width (0: off), texel
//   v[31] where it fades out, from and to (distance from the eye), what it stores for no difference, and from where on the chunks' ground
//         gives way to this one (distance from the eye, 0: nowhere)
// Depth: with the depth switch off (v[12].y = 0) the pass writes 0, the cleared value, so nothing changes (the scenery covers it, as it
// always did). With it on (distant trees) the pass writes the depth of the ground it found, by the formula the scenery's projection gives
// (reversed: 1 at the near plane, 0 at the far one, n (f - d) / ((f - n) d) for a point d in front of the eye). Inside the chunk view's
// square the chunks must win over it wherever it stands higher than they do, so there it writes the depth at which the ray leaves the
// square, behind every chunk; or, where their ground is thinned out to show this one, a little under this one's. (Not 0: that is the sky, and the clouds would be drawn over the ground wherever the chunks leave some of it bare.)
layout(set = 0, binding = 0) uniform sampler2D u_color;
layout(set = 0, binding = 1) uniform sampler2D u_height;
layout(set = 0, binding = 2) uniform Far {
    vec4 v[32];
} far;
layout(set = 0, binding = 3) uniform sampler2D u_lakes; // worldlib::farmap: the lake table, four texels a region
layout(set = 0, binding = 4) uniform sampler2D u_fine;  // worldlib::fardetail: what u_height misses of the mountains

layout(location = 0) in vec2 v_ndc;
layout(location = 0) out vec4 out_color;

#ifdef LOOK
#include "look.glsl"
layout(set = 1, binding = 0) uniform sampler2DShadow u_shadow;

// The shadow of the trees that stand on this ground beyond the chunks (and of the chunks' own at their edge): the two widest maps, as look.frag's sun_shadow.
float near_shadow(vec3 pos, vec3 n, float nl) {
    for (int i = 2; i < 4; i++) {
        // (and a little more than there: the chunks' ground, which this one may lie under, is in the maps too)
        vec3 p = pos + n * (0.3 + lk.texel[i] * (1.0 + 2.0 * (1.0 - nl)));
        vec3 s = (lk.cascade[i] * vec4(p, 1.0)).xyz;
        vec2 e = abs(s.xy - 0.5);
        float m = max(e.x, e.y);
        if (m > 0.492 || s.z <= 0.0 || s.z >= 1.0) {
            continue;
        }
        vec2 base = vec2(float(i & 1), float(i >> 1)) * 0.5;
        float sum = 0.0;
        for (int y = -1; y <= 1; y++) {
            for (int x = -1; x <= 1; x++) {
                sum += textureLod(u_shadow, vec3(base + s.xy * 0.5 + vec2(float(x), float(y)) / 4096.0, s.z), 0.0);
            }
        }
        sum /= 9.0;
        return i == 3 ? mix(sum, 1.0, smoothstep(0.42, 0.492, m)) : sum;
    }
    return 1.0;
}
#endif

const int MAX_STEPS = 576;
const int REFINE = 7;
const int SHADOW_STEPS = 64;
const float SHADOW_SOFT = 5.0;  // the penumbra: the least clearance over the march, times this over the distance (lower is softer)
const float WRAP = 0.45;        // far from the eye the diffuse term wraps round the terminator (the faces turned from the sun fade, not flat)
// The light the chunks do not have (the sun's shadow, the wrap) fades in with the distance outside the chunk view's square, units: none at
// the join, so that the far ground is lit there as the chunks are, all of it 2.7 km out.
const float JOIN_NEAR = 80.0;
const float JOIN_FAR = 900.0;
const float UNDER = 4.0; // units: the chunks' ground is no farther than this below the far one, but for airfields and beds of water
const float GAP_NEAR = 30.0; // units: the far surface is lowered fully within this distance of an eye that is under it, and not at all beyond GAP_FAR
const float GAP_FAR = 300.0;
const float LAKE_REGION = 80.0; // worldgen::zones::REGION, in units
const int LAKE_REGIONS = 513;   // worldlib::farmap::LAKE_REGIONS
const int FIELD = 4 * LAKE_REGIONS; // and its FIELD and FIELD_TEXEL (units)
const float FIELD_TEXEL = 3.28;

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

// How much of the fine map counts at a point: all of it round the eye, none far off, and on the way the ground changes its shape slowly.
float fine_share(vec2 p) {
    return far.v[30].z > 0.0 ? 1.0 - smoothstep(far.v[31].x, far.v[31].y, length(p - g_eye)) : 0.0;
}

float fine_texel(ivec2 i, int last) {
    vec4 t = texelFetch(u_fine, clamp(i, ivec2(0), ivec2(last)), 0);
    return (t.r * 65280.0 + t.g * 255.0) / 65535.0;
}

// The mountains' height that the far map's texels miss at a point, units.
float fine_height(vec2 p) {
    vec4 f = far.v[30];
    vec2 q = p - f.xy;
    float h;
    if (g_packed) {
        vec2 t = q / f.w - 0.5;
        vec2 u = fract(t);
        ivec2 i = ivec2(floor(t));
        int last = int(f.z / f.w + 0.5) - 1;
        h = mix(mix(fine_texel(i, last), fine_texel(i + ivec2(1, 0), last), u.x), mix(fine_texel(i + ivec2(0, 1), last), fine_texel(i + ivec2(1, 1), last), u.x), u.y);
    } else {
        h = textureLod(u_fine, q / f.z, 0.0).r;
    }
    return h * g_span - far.v[31].z;
}

float texel_height(ivec2 i) {
    int n = int(g_n);
    i = clamp(i, ivec2(0), ivec2(n - 1));
    vec4 t = texelFetch(u_height, i, 0);
    return (t.r * 65280.0 + t.g * 255.0) / 65535.0;
}

// How far a point is outside the chunk view's square, units (0 inside).
float beyond_chunks(vec2 p) {
    return length(max(max(g_square.xy - p, p - g_square.zw), vec2(0.0)));
}

// The height of the ground at a point (units, relative to the maps' corner).
float coarse_ground(vec2 p) {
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
    return h * g_span - g_zero;
}

float ground(vec2 p) {
    float h = coarse_ground(p);
    float share = fine_share(p);
    if (share > 0.0) {
        h += share * fine_height(p);
    }
    if (g_bias > 0.0) {
        h -= g_bias * (1.0 - smoothstep(0.0, g_feather, beyond_chunks(p)));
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

// The lake table of the rolling land (worldlib::farmap, IsleWater): a byte for every FIELD_TEXEL of the island, the distance to the nearest shore.
float field_texel(ivec2 i) {
    vec4 t = texelFetch(u_lakes, ivec2((i.y & 3) * LAKE_REGIONS + (i.x >> 2), i.y >> 2), 0); // (the texture is four rows of it wide)
    return t[i.x & 3];
}

// The distance from w, in the world, to the nearest shore of a lake or river, units, negative in the water.
float field_distance(vec2 w) {
    vec2 t = w / FIELD_TEXEL + 0.5 * float(FIELD) - 0.5;
    ivec2 i = ivec2(floor(t));
    if (i.x < 0 || i.y < 0 || i.x >= FIELD - 1 || i.y >= FIELD - 1) {
        return 1.0e6;
    }
    vec2 f = t - vec2(i);
    float a = mix(field_texel(i), field_texel(i + ivec2(1, 0)), f.x);
    float b = mix(field_texel(i + ivec2(0, 1)), field_texel(i + ivec2(1, 1)), f.x);
    return (mix(a, b, f.y) * 255.0 - 128.0) * 0.08;
}

// The distance from p to the shore of the lake of its region, units, negative in the water (worldlib::farmap: the table and its records; a
// lake's water lies wholly inside its region, so there is no other to look at). Large where the region has none.
float shore_distance(vec2 p) {
    if (far.v[14].x < 0.0) {
        return field_distance(p + far.v[14].zw);
    }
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

float world_noise(vec2 p, int salt);

// worldgen::island::wave: noise in -1..1, `len` in units
float coast_wave(vec2 w, float len, int salt) {
    float off = far.v[15].w;
    return 2.0 * world_noise(w / len + vec2(mod(off, 1000.0), floor(off / 1000.0)), salt) - 1.0;
}

float step01(float t) {
    t = clamp(t, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

float world_hash(ivec2 i, int salt);

// worldgen::island::wave_d: the noise and its gradient
vec3 coast_wave_d(vec2 w, float len, int salt) {
    float off = far.v[15].w;
    vec2 p = w / len + vec2(mod(off, 1000.0), floor(off / 1000.0));
    vec2 i = floor(p);
    vec2 t = p - i;
    vec2 u = t * t * (3.0 - 2.0 * t);
    vec2 g = 6.0 * t * (1.0 - t);
    ivec2 c = ivec2(i);
    float a = world_hash(c, salt);
    float b = world_hash(c + ivec2(1, 0), salt);
    float d = world_hash(c + ivec2(0, 1), salt);
    float e = world_hash(c + ivec2(1, 1), salt);
    float n = mix(mix(a, b, u.x), mix(d, e, u.x), u.y);
    return vec3(2.0 * n - 1.0, 2.0 * g.x * mix(b - a, e - d, u.y) / len, 2.0 * g.y * (mix(d, e, u.x) - mix(a, b, u.x)) / len);
}

// worldgen::island::ripple; q: from the island's middle
float coast_ripple(vec2 w, vec2 q, float d, vec4 len, vec4 amp, float scale) {
    float most = (amp.x + amp.y + amp.z + amp.w) * scale;
    float fade = step01((most * 1.9 - abs(d)) / (most * 0.85));
    if (fade <= 0.0) {
        return d;
    }
    vec3 s = vec3(d, -q / max(length(q), 0.01));
    for (int i = 0; i < 4; i++) {
        float k = scale * fade * (i < 2 ? 1.0 : step01((600.0 * scale - abs(s.x)) / (250.0 * scale)));
        if (amp[i] > 0.0 && k > 0.0) {
            s += amp[i] * k * coast_wave_d(w, len[i], 60 + i);
        }
    }
    return s.x / (1.0 + (max(length(s.yz), 1.0) - 1.0) * (1.0 - step01((abs(s.x) - 90.0) / 300.0)));
}

// worldgen::island::lagoon
float coast_lagoon(vec2 w, float d) {
    if (d <= 0.0) {
        return d;
    }
    float k = step01((coast_wave(w, 700.0, 64) - 0.2) / 0.3);
    if (k <= 0.0) {
        return d;
    }
    float wide = 16.0 * coast_wave(w, 200.0, 65);
    float mid = 65.0 + wide;
    float inlet = max((0.45 - coast_wave(w, 90.0, 66)) * 40.0 + (1.0 - k) * 160.0, d - mid);
    float s = min(abs(d - mid) - (-81.0 + (117.0 + wide) * k), inlet);
    return s < 0.0 ? s * 0.3 : min(d, s);
}

// Signed distance from p to the shoreline of the island or an islet, as worldgen::island::coast_dist_raw has it (units, positive on land,
// negative at sea; 1e6 when off).
float island_shore_distance(vec2 p) {
    float lr = far.v[16].x;
    if (lr <= 0.0) {
        return 1.0e6;
    }
    vec2 w = p + far.v[14].zw;
    float a = atan(w.y, w.x);
    vec4 ph = far.v[17];
    float v = 0.42 * sin(2.0 * a + ph.x)
            + 0.28 * sin(3.0 * a + ph.y)
            + 0.18 * sin(5.0 * a + ph.z)
            + 0.12 * sin(8.0 * a + ph.w);
    float sr = lr * (1.0 - far.v[16].y * (v + 1.0) * 0.5);
    float best = coast_lagoon(w, coast_ripple(w, w, sr - length(w), vec4(2100.0, 850.0, 300.0, 85.0), vec4(750.0, 320.0, 100.0, 22.0), far.v[16].w));
    if (best >= 0.0) {
        return best;
    }
    for (int i = 18; i < 30; i += 2) {
        vec2 q = w - far.v[i].xy;
        float d = length(q);
        float r = far.v[i].z;
        float scale = r / 450.0;
        if (r <= 0.0 || max(r + 124.0 * scale - d, (r + 124.0 * scale - d) * 0.25) <= best) {
            continue;
        }
        vec2 u = d > 0.01 ? q / d : vec2(1.0, 0.0);
        vec4 h = far.v[i + 1];
        float t = 0.6 * ((u.x * u.x - u.y * u.y) * h.x + 2.0 * u.x * u.y * h.y)
                + 0.4 * (u.x * (4.0 * u.x * u.x - 3.0) * h.z + u.y * (3.0 - 4.0 * u.y * u.y) * h.w);
        best = max(best, coast_ripple(w, q, r * (1.0 - far.v[16].y * (t + 1.0) * 0.5) - d, vec4(1.0, 450.0, 140.0, 42.0), vec4(0.0, 80.0, 35.0, 9.0), scale));
    }
    return best;
}

// How much of the pixel at p is water (x), how far from the shore it is, 0 the pale rim to 1 the deep (y), and the distance to the shore on
// land, units (z, for the look's sand); `px` the pixel's size there.
vec3 water(vec2 p, float px) {
    float s = min(shore_distance(p), island_shore_distance(p));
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

// The chunks' ground changes colour from triangle to triangle (worldgen::colour: grass_colour and cover_colour, taken at the centroid of
// each half of a 1-unit cell). The colour map holds the mean of that; near the join the same changes are laid round it, from the same
// noise at the same points, so that the ground does not turn flat at the edge of the chunk view. All of it sRGB, as the vertices are.
float world_hash(ivec2 i, int salt) { // worldgen::hash::hash2
    uint h = (uint(i.x) * 0x27d4eb2du) ^ (uint(i.y) * 0x165667b1u) ^ (uint(salt) * 0x9e3779b1u);
    h ^= h >> 15;
    h *= 0x85ebca6bu;
    h ^= h >> 13;
    h *= 0xc2b2ae35u;
    h ^= h >> 16;
    return float(h) / 4294967296.0;
}

float world_noise(vec2 p, int salt) { // worldgen::noise::vnoise2
    vec2 i = floor(p);
    vec2 f = p - i;
    f = f * f * (3.0 - 2.0 * f);
    ivec2 c = ivec2(i);
    float a = mix(world_hash(c, salt), world_hash(c + ivec2(1, 0), salt), f.x);
    float b = mix(world_hash(c + ivec2(0, 1), salt), world_hash(c + ivec2(1, 1), salt), f.x);
    return mix(a, b, f.y);
}

vec3 linear_of(vec3 c) {
    return pow((c + 0.055) / 1.055, vec3(2.4));
}

vec3 srgb_of(vec3 c) {
    return 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055;
}

// The colours of worldgen::colour's palette that the ground uses, linear (GRASS, LUSH, DEAD_GRASS, LEAF_LITTER, BARE_SOIL, OCHRE)
const vec3 GRASS_0 = vec3(0.168269, 0.346704, 0.107023);
const vec3 GRASS_1 = vec3(0.230740, 0.407240, 0.147027);
const vec3 GRASS_2 = vec3(0.337164, 0.485150, 0.215861);
const vec3 LUSH = vec3(0.114435, 0.274677, 0.072272);
const vec3 DEAD_GRASS = vec3(0.630757, 0.527115, 0.135633);
const vec3 LITTER_0 = vec3(0.485150, 0.266356, 0.090842);
const vec3 LITTER_1 = vec3(0.323143, 0.162029, 0.051269);
const vec3 BARE_SOIL = vec3(0.391572, 0.296138, 0.162029);
const vec3 OCHRE = vec3(0.564712, 0.274677, 0.093059);
const vec3 ROCK = vec3(0.266356, 0.238398, 0.194618); // MOUNTAIN_ROCK, MOUNTAIN_HIGH
const vec3 ROCK_HIGH = vec3(0.473531, 0.445201, 0.401978);
const vec3 SNOW = vec3(0.887923, 0.913099, 0.947307); // MOUNTAIN_SNOW

float cover_share(float n, float at, float most) {
    return clamp((n - at) / (1.0 - at) * 2.2, 0.0, 1.0) * most;
}

// The temperate ground of a chunk triangle whose centroid is at w (world, game units); og, oc: the seed's offsets of the noise.
vec3 patch_colour(vec2 w, float og, float oc) {
    float n = world_noise(w / 300.0 + vec2(9.0 + og, 4.0 + og * 0.37), 1) * 0.65 + world_noise(w / 95.0 + vec2(og, -og), 2) * 0.35;
    float k = clamp((n - 0.25) / 0.5, 0.0, 1.0) * 2.0;
    vec3 c = k < 1.0 ? mix(GRASS_0, GRASS_1, k) : mix(GRASS_1, GRASS_2, k - 1.0);
    vec2 o = vec2(oc * 0.71, -oc * 0.43);
    c = mix(c, LUSH, cover_share(world_noise(w / 260.0 + o + vec2(4.0, -4.0), 34), 0.55, 0.45));
    c = mix(c, DEAD_GRASS, cover_share(world_noise(w / 420.0 + o + vec2(1.0, -1.0), 31), 0.6, 0.5));
    float litter = cover_share(world_noise(w / 150.0 + o + vec2(2.0, -2.0), 32), 0.7, 0.5);
    if (litter > 0.0) {
        c = mix(c, mix(LITTER_0, LITTER_1, world_noise(w / 60.0 + vec2(5.0, -3.0), 34)), litter);
    }
    c = mix(c, BARE_SOIL, cover_share(world_noise(w / 200.0 + o + vec2(3.0, -3.0), 33), 0.68, 0.6));
    return srgb_of(c);
}

// The relief tones (worldgen::colour, relief_colour) of the island's ground: RELIEF_HOLLOW, RELIEF_TOP, RELIEF_SLOPE, and terrain.rs, height_scale.
const vec3 HOLLOW_TONE = vec3(0.093059, 0.205079, 0.080220);
const vec3 TOP_TONE = vec3(0.545724, 0.508881, 0.250158);
const vec3 SLOPE_TONE = vec3(0.417885, 0.376262, 0.266356);
const float HEIGHT_SCALE = 5130.0;

// How much of the ground is the mountains' rock (worldgen::colour, mountain_banded), at a height (game units) and a slope (a ratio).
float rock_share(float high, float slope, float jitter) {
    return max(0.6 * step01((high - 4200.0 - (jitter - 0.5) * 2400.0) / 5000.0), 0.95 * step01((slope - 0.26) / 0.36));
}

// The mountains' rock and strata pixel by pixel (the snow comes after, in main). The colour map has the right amount of rock, by the slope
// of the mountains alone, but its texels are too large to tell a ledge from a slope (v[18].w: its tree line is even, too). So this lays only
// the difference between the ground here (`slope`) and the map's own surface (`coarse`): the hills are in both and cancel. `c` and `green`
// (the grass under the rock, without the relief tones) sRGB; w: the place in the world, game units; `fine` 1 to 0: how much of what is smaller shows.
vec3 mountain(vec3 c, vec3 green, vec2 w, float high, float slope, float coarse, float fine) {
    float jitter = world_noise(w / 800.0, 41);
    float grit = fine > 0.0 ? mix(0.5, world_noise(w / 130.0, 42), fine) : 0.5;
    float up = step01((high - 6000.0) / 14000.0);
    float rock = rock_share(high, slope, jitter);
    float has = rock_share(high, coarse, 0.5);
    vec3 dark = mix(ROCK * vec3(0.776, 0.760, 0.744), ROCK, 0.5 * up);
    vec3 pale = mix(ROCK, ROCK_HIGH, up);
    vec3 col = linear_of(c);
    if (rock > has) {
        col = mix(col, 0.5 * (dark + pale), (rock - has) / (1.0 - has));
    } else if (has > 0.0) {
        vec3 grass = mix(linear_of(green), mix(HOLLOW_TONE, TOP_TONE, clamp(high / HEIGHT_SCALE, 0.0, 1.0)), 0.24);
        col = mix(col, mix(grass, SLOPE_TONE, min(slope * 2.1, 0.42)), (has - rock) / has);
    }
    // (the chunks have the bands at their nodes, 3 m apart: 0.55 here for 0.8 there)
    float band = step01(abs(fract(high / 380.0 + jitter * 5.0 + grit * 0.6) * 2.0 - 1.0));
    return srgb_of(max(col + (pale - dark) * (0.55 * (band - 0.5) * rock * fine), vec3(0.0)));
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
#endif
    float horiz = max(length(ray.xz), 1.0e-4);
    float t_max = radius / horiz;
    float t = 0.0;
    gl_FragDepth = 0.0;
    if (o.y > hmax) {
        if (ray.y >= 0.0) {
#ifdef LOOK
            vec3 raw = lk_sky_full(ray, light, at);
            out_color = vec4(lk_finish(raw), 1.0 - smoothstep(2.5, 8.0, raw.g));
#else
            out_color = vec4(sky_colour(ray, v7.rgb, v6.rgb, light, v8.x), 1.0);
#endif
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
        // (shorter where the fine heights are: their crests are sharp, and a long step passes over one)
        float floor_step = (far.v[30].z > 0.0 && t < far.v[31].y ? 0.005 : 0.016) * t + 0.05;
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
#ifdef LOOK
        vec3 raw = lk_sky_full(ray, light, at);
        out_color = vec4(lk_finish(raw), 1.0 - smoothstep(2.5, 8.0, raw.g));
#else
        out_color = vec4(sky_colour(ray, v7.rgb, v6.rgb, light, v8.x), 1.0);
#endif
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

    float share = fine_share(p.xz);
    float e = mix(0.6 * g_texel, 1.2 * far.v[30].w, share);
    float hx = ground(p.xz + vec2(e, 0.0)) - ground(p.xz - vec2(e, 0.0));
    float hz = ground(p.xz + vec2(0.0, e)) - ground(p.xz - vec2(0.0, e));
    vec3 n = normalize(vec3(-hx, 2.0 * e, -hz));

    // depth of the ground found (see the top)
    vec4 v12 = far.v[12];
    float thin = far.v[31].w; // from this far from the eye on the chunks' ground gives way to this one (look.frag; 0: nowhere)
    bool shows = thin > 0.0 && length(p.xz - o.xz) > thin;
    if (v12.y > 0.5) {
        vec4 sq = g_square + vec4(-1.0, -1.0, 1.0, 1.0);
        float td = t;
        if (p.x >= sq.x && p.x <= sq.z && p.z >= sq.y && p.z <= sq.w) {
            vec2 way = max(abs(ray.xz), vec2(1.0e-6));
            vec2 side = vec2(ray.x > 0.0 ? sq.z : sq.x, ray.z > 0.0 ? sq.w : sq.y);
            vec2 leave = abs(side - o.xz) / way;
            td = max(t, min(leave.x, leave.y));
            if (shows) {
                // the chunks' ground is thin here: what is deeper than UNDER below this one stays hidden, or a ridge would show the valley behind it
                td = min(td, t + UNDER / max(-dot(ray, n), 0.004));
            }
        }
        float d = td * dot(ray, v0.xyz);
        if (d > v12.z) {
            gl_FragDepth = clamp(v12.z * (v12.w - d) / ((v12.w - v12.z) * d), 0.0, 1.0);
        }
    }

    // the surface: colour from the colour map
    vec4 tex = textureLod(u_color, p.xz / g_extent, 0.0);
    vec3 col = tex.rgb;
    float steep = clamp(length(n.xz) / max(n.y, 0.05), 0.0, 1.0);
    float height = ground(p.xz);
    float away = smoothstep(JOIN_NEAR, JOIN_FAR, beyond_chunks(p.xz)); // 0 at the edge of the chunk view, 1 well beyond it
    // variation the colour map does not hold, on grass only (the colour says so): the chunks' own patches while a triangle of theirs is
    // about a pixel or more, and a slow patchwork of lush and dry on a 6 km scale farther out. The relief tones of the colour map press
    // the patches together as they do in the chunks.
    float grass = smoothstep(-0.02, 0.04, tex.g - tex.r) * smoothstep(0.04, 0.12, tex.g - tex.b);
    float grain = 1.0 - smoothstep(0.7, 1.8, t * pixel);
    float exposure = clamp(height * 100.0 / 8.0, 0.0, 1.0);
    float press = (1.0 - 0.24 * exposure) * (1.0 - min(steep * 2.1, 0.42) * exposure);
    vec4 v15 = far.v[15];
    float o_cover = floor(v15.w / 1000.0);
    float o_grass = v15.w - 1000.0 * o_cover;
    vec2 cell = floor(p.xz);
    vec2 corner = far.v[14].zw; // the maps' corner in the world, whole units
    vec3 change = vec3(0.0);
    // (not where the chunks cover the ground: this pass shades those pixels too, before they are drawn over)
    bool covered = p.x > g_square.x + 1.0 && p.x < g_square.z - 1.0 && p.z > g_square.y + 1.0 && p.z < g_square.w - 1.0 && !shows;
    if (grass > 0.0 && grain > 0.0 && !covered) {
#ifdef LOOK
        vec2 from = p.xz + corner; // the look's chunks blend their colours across the triangles
#else
        vec2 f = p.xz - cell;
        float third = f.x + f.y <= 1.0 ? 1.0 / 3.0 : 2.0 / 3.0;
        vec2 from = cell + corner + third;
#endif
        change += grain * (patch_colour(from * 100.0, o_grass, o_cover) - v15.rgb);
    }
    if (grass > 0.0 && away > 0.0) {
        vec2 w = (p.xz + corner) * 100.0;
        float m = world_noise(w / 6000.0 + vec2(3.0 + o_grass, -5.0 - o_grass * 0.37), 51);
        vec3 mean = linear_of(v15.rgb);
        vec3 tint = m > 0.5 ? mix(mean, LUSH, (m - 0.5) * 0.7) : mix(mean, DEAD_GRASS, (0.5 - m) * 0.5);
        change += away * (srgb_of(tint) - v15.rgb);
    }
    col = max(col + grass * press * change, vec3(0.0));
    // and on sand (redder than green) slow stains of ochre on a 7 km scale, again only away from the join
    float sand = smoothstep(0.02, 0.08, tex.r - tex.g) * away;
    if (sand > 0.0) {
        float m = world_noise((p.xz + corner) * 100.0 / 7000.0 + vec2(3.0, -7.0), 5);
        col = mix(col, srgb_of(OCHRE), sand * press * max(m - 0.55, 0.0) * 0.8);
    }
    // the strata of the mountains' rock (worldgen::colour, mountain_colour), of which the colour map has the mean, while they are to be seen.
    // (The chunks have them at their nodes only, 3 m apart, which takes a good part of the contrast: 0.5 here for 0.8 there.)
    float high = height * 100.0;
    float bands = 1.0 - smoothstep(0.35, 1.1, t * pixel);
    if (far.v[18].w > 0.5) {
        if (high > 2900.0 || steep > 0.22) {
            float whole = length(n.xz) / max(n.y, 0.05);
            float coarse = whole;
            if (share > 0.0) {
                // the slope of the map without the fine heights, over the same way as beyond them
                float e = g_texel * 0.6;
                float gx = coarse_ground(p.xz + vec2(e, 0.0)) - coarse_ground(p.xz - vec2(e, 0.0));
                float gz = coarse_ground(p.xz + vec2(0.0, e)) - coarse_ground(p.xz - vec2(0.0, e));
                coarse = length(vec2(gx, gz)) / (2.0 * e);
            }
            col = mountain(col, v15.rgb, (p.xz + corner) * 100.0, high, whole * mix(1.16, 1.0, share), coarse * 1.16, bands);
        }
    } else if (bands > 0.0 && (high > 3000.0 || steep > 0.26)) {
        vec2 w = (p.xz + corner) * 100.0;
        float jitter = world_noise(w / 800.0, 41);
        float grit = world_noise(w / 130.0, 42);
        float rock = max(0.6 * step01((high - 4200.0 - (jitter - 0.5) * 2400.0) / 5000.0), 0.95 * step01((steep - 0.26) / 0.36));
        float up = step01((high - 6000.0) / 14000.0);
        // (no snow on an island here: it is laid over the strata below)
        float snow = far.v[16].x > 0.0 ? 0.0 : step01((high - 17000.0 - (jitter - 0.5) * 5200.0) / 3200.0) * (1.0 - 0.9 * step01((steep - 0.46) / 0.4));
        float band = step01(abs(fract(high / 380.0 + jitter * 5.0 + grit * 0.6) * 2.0 - 1.0));
        vec3 dark = mix(ROCK * vec3(0.776, 0.760, 0.744), ROCK, 0.5 * up);
        vec3 pale = mix(ROCK, ROCK_HIGH, up);
        col = srgb_of(max(linear_of(col) + (pale - dark) * (0.5 * (band - 0.5) * rock * (1.0 - snow) * bands), vec3(0.0)));
    }
    // an island's snow (colour.rs, snow_of: the same numbers and the same noise). Its line is ragged on a scale of 24 m, less than a texel of
    // the colour map, which leaves it out (colour.rs, far_snow_of). Where that is smaller than some pixels it is a wider, even fade.
    if (far.v[16].x > 0.0 && high > 5500.0) {
        vec2 w = (p.xz + corner) * 100.0;
        float even = smoothstep(1.0, 4.0, t * pixel);
        float line = 8500.0 + (world_noise(w / 800.0, 41) - 0.5) * 2600.0 * (1.0 - even) + (world_noise(w / 130.0, 42) - 0.5) * 700.0 * bands - 900.0 * even;
        float snow = step01((high - line) / (2200.0 + 1800.0 * even));
        // how steep it is, over a shorter way than the light asks: the chunks have 1.0 (relief.rs, slope), which would show the texels here
        if (snow > 0.0 && share > 0.0) {
            float gx = ground(p.xz + vec2(2.0, 0.0)) - ground(p.xz - vec2(2.0, 0.0));
            float gz = ground(p.xz + vec2(0.0, 2.0)) - ground(p.xz - vec2(0.0, 2.0));
            steep = mix(steep, 0.25 * length(vec2(gx, gz)), share);
        }
        col = srgb_of(mix(linear_of(col), SNOW, snow * (1.0 - 0.9 * step01((steep - 0.75) / 0.4))));
    }
    // forest: tinted in beyond the stand-in trees (their radius, v[13].w; 0 without them: then beyond the chunk view, as the chunks
    // past the detail radius have no trees, so near the join the ground is bare)
    float ramp = far.v[13].w > 0.0 ? smoothstep(0.85 * far.v[13].w, 1.05 * far.v[13].w, t) : smoothstep(v8.w, v9.x, t);
    // the trees thin out on high and steep ground (scatter.rs: none above 190 m or steeper than 40%), and so does the tint
    float keep = (1.0 - smoothstep(30.0, 63.0, height)) * (1.0 - smoothstep(0.15, 0.4, steep));
    col = mix(col, v9.yzw, tex.a * ramp * 0.55 * keep);
    // water: flat, deep with a pale rim, as the chunks colour it
    vec3 lake = water(p.xz, t * pixel);
    float wet = lake.x;
#ifndef LOOK
// (in the look the water is put in by its own light below, and v[13].xyz holds the eye)
    col = mix(col, mix(far.v[13].rgb, v10.rgb, lake.y), wet);
#endif
    n = normalize(mix(n, vec3(0.0, 1.0, 0.0), wet));
    // detail the texels cannot hold: roughens the shading normal (more where the ground is steep) and varies the colour a little, less
    // and less with distance (it is far smaller than a pixel beyond a few kilometres). Not where the fine heights are: the chunks' ground has none
    // of it, and the join would show.
    float dfade = (1.0 - smoothstep(600.0, 2800.0, t)) * (1.0 - share);
    if (dfade > 0.0 && wet < 1.0) {
        float rough = (0.12 + smoothstep(0.06, 0.35, steep)) * dfade * (1.0 - wet);
        vec2 q = p.xz;
        float gdx = ground_detail(q + vec2(0.7, 0.0)) - ground_detail(q - vec2(0.7, 0.0));
        float gdz = ground_detail(q + vec2(0.0, 0.7)) - ground_detail(q - vec2(0.0, 0.7));
        n = normalize(n + vec3(-gdx, 0.0, -gdz) * (rough / 1.4));
        col *= 1.0 + (value_noise(q / 9.0) - 0.5) * 0.2 * dfade * (1.0 - wet) * (1.0 - grass * grain);
    }

    float ambient = v5.w;
    float wrap = WRAP * away * (1.0 - wet); // not on water: the chunks' water is as flat and lit straight
    float diff = clamp((dot(n, light) + wrap) / (1.0 + wrap), 0.0, 1.0);
    float lit = min(ambient + (1.0 - ambient) * diff, 1.0);
    // the sun's shadow (the chunks cast none and receive none, so near the join it would only make a step)
    float sh = 1.0;
    if (away > 0.0) {
        sh = mix(1.0, sun_shadow(p + n * (g_texel * 0.1), light, hmax), away);
    }
#ifdef LOOK
    // the ground's own pattern as look.frag has it, as far as it shows at this distance, and the same light
    vec3 w = at + (p - o);
    float clouds = lk_cloud_shade(w, light);
    if (length(p - o) < 700.0) {
        // (the maps are laid out in the renderer's space, whose origin is lk.origin in the world)
        sh *= near_shadow(w - vec3(lk.origin.x, 0.0, lk.origin.y), n, clamp(dot(n, light), 0.0, 1.0));
    }
#ifdef LK_TIME
    vec3 bare = wx_ground(lk_ground(lk_linear(col), w.xz, length(p - o) / 700.0), w.xz, length(p - o) / 700.0, n.y);
    vec3 lcol = bare * (lk_sun(light) * (diff * sh * clouds) + lk_ambient(n));
#else
    vec3 lcol = lk_ground(lk_linear(col), w.xz, length(p - o) / 700.0) * (lk_sun(light) * (diff * sh * clouds) + lk_ambient(n));
#endif
    // the wet sand round the water, as the chunks have it
    float shore = (1.0 - smoothstep(0.3, 1.4, lake.z)) * (1.0 - wet);
    if (shore > 0.0) {
        lcol = mix(lcol, lk_water_bed(w.xz, t * pixel / max(-ray.y, 0.05)) * (lk_sun(light) * (diff * sh * clouds) + lk_ambient(n)), shore);
    }
    if (wet > 0.0) {
        // the chunks' water (look.glsl), with every ripple too small to see
        vec3 up = vec3(0.0, 1.0, 0.0);
        lcol = mix(lcol, lk_water_light(lk_water_albedo(0.3 + 0.7 * lake.y), up, ray, light, sh * clouds, w, 1.0), wet);
    }
    col = lk_finish(lk_haze(lcol, p - o, light, v6.w, v7.w));
    float edge_l = length((p - o).xz);
    if (edge_l > 0.9 * radius) {
        vec3 sky = lk_finish(lk_sky_full(ray, light, at));
        col = mix(col, sky, smoothstep(0.9 * radius, radius, edge_l));
    }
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
    if (edge > 0.9 * radius) {
        vec3 sky = sky_colour(ray, v7.rgb, v6.rgb, light, v8.x);
        col = mix(col, sky, smoothstep(0.9 * radius, radius, edge));
    }
    out_color = vec4(min(col, vec3(1.0)), 1.0);
}
