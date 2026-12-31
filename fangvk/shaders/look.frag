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

layout(location = 0) in vec3 v_normal;
layout(location = 1) in vec3 v_color;
layout(location = 2) in vec3 v_rel;
layout(location = 3) flat in float v_mat;
#ifdef PLANTS
layout(location = 4) in vec3 v_shade; // what hardly changes over a blade of grass: plant.vert has worked it out
layout(location = 5) in vec3 v_keep;
layout(location = 6) in vec3 v_air;
layout(location = 7) in vec2 v_blade; // x: blade height 0..1, y: rolling wind-wave crest intensity
#endif

layout(location = 0) out vec4 out_color;

#define LK_SET 0 // the look's own set
#include "look.glsl"
#include "people.glsl"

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
const int CROWN = 30; // the leaves of the branching trees (grove.vert gives them this number)
const int FARCROWN = 31; // a branching tree's stand-in beyond the chunks (tree.vert)
const float FAR_SUN = 0.62; // of the sun reaches the leaves of a crown, on average
const int CARPAINT = 23;
const int CARGLASS = 24;
const int TAILLAMP = 25;
const int PAINT = 16;
const int STREET = 26; // the road, its kerbs and the gravel beside them: their corners carry data (worldlib street.rs)
const int KERB = 27;
const int VERGE = 28;
const int INDOOR = 64; // added to a material inside a house
const int LIT = 32; // added to a material that can give light of its own
#ifdef LK_TIME
const int LAMPGLASS = 29; // the glass of a street lamp or a porch lamp (fang::batch MAT_LAMP)
layout(set = LK_SET, binding = 7) uniform sampler2DShadow u_spot;
#define SPOT_SHADOW 1
#define ROOM_SCOPE 1
#include "roomlight.glsl"
#include "night_scene.glsl"
#define WEATHER 1
#endif

#include "look_shadow.glsl"

// 1 while a pattern of `size` units is several pixels wide, 0 when it is smaller than about two.
float seen(float size, float pixel) {
    return clamp(1.6 - 3.2 * pixel / size, 0.0, 1.0);
}

#ifdef WEATHER
#include "weather_scene.glsl"
#endif

#include "meadow.glsl"

// A thin line (a joint, a lip) `width` units wide: how much of it to draw, fading to its average before it is a pixel wide.
float line_seen(float width, float pixel) {
    return clamp(1.5 * width / pixel - 0.5, 0.0, 1.0);
}

#include "street.glsl"
#include "rooms.glsl"
#ifndef PLANTS
#include "glass.glsl"
#endif
#if !defined(ROAD) && !defined(THINGS) && !defined(LEAVES)
#define WALLS 1 // trees, plants, zombies, people and the far roads have none, and each of their pipelines is compiled by itself: without them it takes a browser a quarter less
#endif

// A lake. The vertex colour is not a colour here but chunk.rs's water_data: the depth over the bed, the distance from the shore and the
// shallow to deep share. The water thins to the wet sand of the bed at its edge, along a line that noise makes of the mesh's straight
// one, with a little foam on it.
vec3 water(vec3 pos, vec3 w, vec3 view, vec3 l, float pixel) {
    float depth = v_color.r * 48.0 - 4.0;  // game units (3 cm)
    float shore = v_color.g * 1000.0 - 200.0;
    float t = lk.origin.z;
    vec2 p = w.xz;
    float ragged = mix(0.5, lk_noise(p, 2.0), clamp(1.6 - 3.2 * pixel * 2.0, 0.0, 1.0));
    float fine = mix(0.5, lk_noise(p + vec2(0.0625, 0.125) * t, 8.0), clamp(1.6 - 3.2 * pixel * 8.0, 0.0, 1.0));
    // far off the edge is where the mesh has it and the shallows are the rim's colour, as the far pass has them
    float near = 1.0 - smoothstep(40.0, 200.0, length(v_rel));
    float in_water = depth - near * (3.2 * ragged * ragged + 1.2 * fine);
    float there = smoothstep(-0.3, 0.9 + min(10.0 * pixel, 2.0), in_water);
    float sun = sun_shadow(pos, vec3(0.0, 1.0, 0.0), clamp(l.y, 0.0, 1.0), 1.0) * lk_cloud_shade(w, l);
    vec3 up = vec3(0.0, 1.0, 0.0);
    vec3 bed = lk_water_bed(p, pixel);
    vec3 dry = bed * (lk_sun(l) * (max(l.y, 0.0) * sun) + lk_ambient(up));
    if (there <= 0.0) {
        return dry;
    }
    float deep = clamp(0.6 * smoothstep(0.0, 450.0, shore) + 0.4 * v_color.b, 0.0, 1.0);
    float clear = near * exp(-max(shore, 0.0) / 130.0) * (1.0 - smoothstep(4.0, 20.0, depth));
    vec3 albedo = mix(lk_fresh_albedo(deep, 0.22), bed * vec3(0.56, 0.66, 0.50), 0.80 * clear);
    float lost;
    vec3 n = lk_water_normal(p, t, pixel, lost);
#ifdef WEATHER
    if (day.air.z > 0.0) {
        vec2 rings = wx_rings(p, t, day.air.z, pixel);
        n = normalize(n + vec3(-rings.x, 0.0, -rings.y));
    }
#endif
    vec3 col = lk_water_light(albedo, n, view, l, sun, w, lost);
    // foam: a broken line at the edge and a fainter one a little out that comes and goes
    float line = smoothstep(-0.2, 0.6, in_water) * (1.0 - smoothstep(0.9, 2.2, in_water));
    float swell = abs(fract(t / 8.0 + lk_noise(p, 0.5)) * 2.0 - 1.0);
    float outer = smoothstep(2.2, 3.2, in_water) * (1.0 - smoothstep(3.4, 4.6, in_water)) * swell;
    float froth = smoothstep(0.45, 0.62, mix(0.5, lk_noise(p + vec2(-0.125, 0.0625) * t, 4.0), clamp(1.6 - 3.2 * pixel * 4.0, 0.0, 1.0)) * 0.6 + 0.4 * fine);
    float foam = (line + 0.4 * outer) * froth * (1.0 - smoothstep(0.02, 0.2, pixel)) * (1.0 - smoothstep(20.0, 90.0, shore));
    col = mix(col, vec3(0.75, 0.78, 0.76) * (lk_sun(l) * (max(l.y, 0.0) * sun) + lk_ambient(up)), 0.6 * foam);
    return mix(dry, col, there);
}

#ifdef PLANTS
#define CLOUD_SHADE(w, l) v_shade.x
#else
#define CLOUD_SHADE(w, l) lk_cloud_shade(w, l)
#endif

// The road and the gardens as a car's side mirrors them, where the ray goes down.
const vec3 BELOW = vec3(0.10, 0.10, 0.09);

void main() {
#ifdef SAMPLE_MASK
    gl_SampleMask[0] = -1;
#endif
    vec3 n = normalize(v_normal);
    vec3 l = pc.light_ambient.xyz;
    vec3 pos = v_rel + pc.cam_fog_end.xyz;
    vec3 w = pos + vec3(lk.origin.x, 0.0, lk.origin.y);
    vec3 view = normalize(v_rel);
    vec3 dx = dFdx(v_rel);
    vec3 dy = dFdy(v_rel);
    float pixel = max(length(dx), length(dy)); // the size of a pixel on the surface, units
#ifdef PLANTS
    vec3 col = v_color; // (linear already)
#else
    vec3 col = lk_linear(v_color);
#endif
#ifdef LEAVES
    // The branching trees' leaves have a shader of their own: the compiler leaves out what is for other materials, and as none of it can `discard`
    // (the sieve below is not for leaves), the graphics card drops what is hidden before it is shaded.
    int mat = CROWN;
    const int grain = 0;
    const bool indoor = false;
    const bool shines = false;
#elif defined(PLANTS)
    // So do the plants through a scope (plant.vert with FAR), for the same reason: they are of three materials, GRASS, LEAF and none, and while one looks
    // through a scope nothing stands between the camera and the player.
    int mat = int(v_mat + 0.5);
    const int grain = 0;
    const bool indoor = false;
    const bool shines = false;
#else
    int packed_mat = int(v_mat + 0.5);
    int mat = packed_mat & 127;
    bool skin = mat == 89 || mat == 90;
    if (skin) {
        int rgb = packed_mat >> 7;
        col = lk_linear(vec3(rgb >> 11, (rgb >> 5) & 63, rgb & 31) / vec3(31.0, 63.0, 31.0));
        mat = mat == 90 ? CARGLASS : CARPAINT;
        packed_mat = mat;
    }
    int grain = (packed_mat >> 7) & 255; // 0: none, else 255 less the heading a level pattern runs along (fang::batch, grain_along)
#ifdef WALLS
    rm_kept = 0.5 * float(packed_mat >> 15);
#endif
    bool indoor = mat >= INDOOR;
    mat = indoor ? mat - INDOOR : mat;
    bool shines = mat >= LIT; // nothing glows yet: the light of the night is docs/design/round3.md part 4
    mat = shines ? mat - LIT : mat;
#endif
#if defined(PLANTS) || defined(LEAVES)
    const bool skin = false;
#endif
    // the walls, floors and ceilings of rooms have numbers that mean ground, bark and earth outdoors: nothing below is to take them for that
    int finish = 0;
#ifdef WALLS
    if (indoor && (mat == ROOM_WALL || mat == ROOM_FLOOR || mat == ROOM_CEILING)) {
        finish = mat;
        mat = mat == ROOM_FLOOR ? WOOD : PLASTER;
    }
#endif
// Adapted in part from dxu/wobble-fx (d5b1d66, MIT), modified: snow forward scattering, prismatic sparkles, cyan SSS rim.
#ifdef WEATHER
    if (indoor && !shines && mat + INDOOR >= RAINDROP) {
        out_color = vec4(lk_haze(wx_falling(mat + INDOOR, pos, v_color), v_rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w), 0.0);
        return;
    }
    // Close 3D organic snowdrifts and track berms (worldvk's snowmesh.rs): zero stippled edge seam.
    if (indoor && !shines && mat + INDOOR == SNOWPACK) {
        float dist_sp = length(v_rel);
        float is_rd = v_color.g;
        vec3 s_col = mix(vec3(0.24, 0.22, 0.20), vec3(0.12, 0.12, 0.13), is_rd);
        vec3 s_n = n;
        float s_spec = 0.0;
        float s_gloss = 24.0;
        float s_mirror = 0.0;
        float s_through = 0.0;
        float s_shine = 0.0;
        float s_wrap = 0.0;
        vec3 s_tint = vec3(1.0);
        vec3 s_sparkle = vec3(0.0);
        float sp_a = clamp((day.air.y - is_rd * 0.35) / (1.0 - is_rd * 0.35), 0.0, 1.0);
        float sp_lies = wx_lying(w.xz, pixel, sp_a);
        wx_snow_optical(w.xz, v_rel.xz, n, view, l, dist_sp, pixel, sp_lies, is_rd, true, s_col, s_n, s_spec, s_gloss, s_mirror, s_through, s_shine, s_wrap, s_tint, s_sparkle);
        float s_nl = dot(s_n, l);
        float s_diff = clamp((s_nl + s_wrap) / (1.0 + s_wrap), 0.0, 1.0);
        float s_cshade = lk_cloud_shade(w, l);
        float s_sun = sun_shadow(pos, n, clamp(dot(n, l), 0.0, 1.0), 1.0) * s_cshade;
        s_sun = nt_sun(s_sun, s_cshade, false);
        vec3 s_light = lk_sun(l);
        vec3 s_around = lk_ambient(s_n) * s_tint;
        // Forward sun scattering through snowdrifts when looking toward the low sun.
        float s_fwd = 0.90 + 0.55 * pow(max(dot(view, l), 0.0), 4.0);
        vec3 s_lit = s_col * (s_light * (s_diff * s_sun * s_fwd) + s_around);
        // Backlit thin-rim cyan-white SSS translucency on sunlit drift/berm crests.
        float s_rim = pow(1.0 - max(dot(s_n, -view), 0.0), 2.5) * v_color.r;
        s_lit += s_light * vec3(0.68, 0.86, 1.0) * (0.18 * s_rim * s_sun);
        if (s_spec > 0.0 && s_sun > 0.0) {
            float s_rough = clamp(sqrt(2.0 / (s_gloss + 2.0)), 0.08, 0.85);
            s_lit += s_light * (s_sun * lk_ggx(s_n, -view, l, s_rough, 0.03) * (0.65 + 0.65 * s_spec));
        }
        float s_sp_max = max(s_sparkle.r, max(s_sparkle.g, s_sparkle.b));
        if (s_sp_max > 0.0 && s_sun > 0.0) {
            s_lit += s_light * s_sparkle * (s_sun * 2.1);
        }
        if (s_mirror > 0.0) {
            vec3 r = reflect(view, s_n);
            r.y = abs(r.y);
            s_lit = mix(s_lit, lk_sky(r, l), s_mirror);
        }
        float s_glow;
        s_lit = nt_surface(s_lit, s_col, v_color, s_n, pos, w, view, 0.0, 36.0, GROUND, false, false, s_glow);
        float s_amb = clamp(dot(s_col * s_around, vec3(0.30, 0.59, 0.11)) / max(dot(s_lit, vec3(0.30, 0.59, 0.11)), 1.0e-4), 0.04, 1.0);
        s_amb *= (1.0 - smoothstep(0.05, 0.35, s_glow)) * (1.0 - lk_haze_share(dist_sp, pc.offset_fog_start.w, pc.cam_fog_end.w));
        out_color = vec4(lk_haze(s_lit, v_rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w), s_amb);
        return;
    }
#endif
#if defined(LK_TIME) && !defined(ROAD) && !defined(LEAVES) && !defined(PLANTS)
    // what of somebody touches the lens, and indoors (who.w 0.1, with the aim 0.15) one's own back while one aims. Who bites one leans into that
    // place too: the dead (the first bit of the grain, people.vert) stay whole
    if (day.who.w > 0.0 && day.who.w < 0.5 && (mat >= SKIN && mat <= SHEEN || mat == 0 && !indoor)) {
        vec3 q = day.who.xyz - pc.cam_fog_end.xyz;
        float far = length(q);
        bool dead = (grain & 1) != 0;
        float gone = 1.05 * (1.0 - smoothstep(0.08, 0.11, length(v_rel)));
        if (day.who.w > 0.12 && day.who.w < 0.2 && !dead && length(v_rel.xz - q.xz) < 0.24) {
            gone = 0.6;
        }
        if (!dead && length(v_rel.xz - q.xz) < 0.2) {
            // the camera is squeezed against one's own back: it is gone, as if one looked with one's own eyes
            gone = max(gone, far < 0.52 ? 1.05 : 0.0);
        }
        ivec2 d = ivec2(gl_FragCoord.xy) & 3;
        int b = ((d.x ^ d.y) & 1) * 8 + (d.y & 1) * 4 + (((d.x ^ d.y) >> 1) & 1) * 2 + ((d.y >> 1) & 1);
        if (gone * 16.0 > float(b) + 0.5) {
            discard;
        }
    }
    // a post, a cupboard or a roof between the camera and the player is a sieve there; people and the ground are not
    if (day.who.w > 0.2 && !(mat >= SKIN && mat <= SHEEN) && mat != GROUND && mat != ASPHALT && mat < STREET) {
        vec3 q = day.who.xyz - pc.cam_fog_end.xyz;
        float far = length(q);
        float t = dot(v_rel, q) / max(far, 1.0e-3);
        if (t > 0.0 && t < far - (day.who.w < 0.5 ? 0.14 : 1.4)) {
            float off = length(v_rel - q * (t / max(far, 1.0e-3)));
            // a wall that runs along the view beside the player hides nobody: only what faces the camera goes
            float faces = abs(dot(normalize(cross(dy, dx)), view));
            float gone = 0.9 * (1.0 - smoothstep(0.7, 1.0, off * far / (t * day.who.w))) * smoothstep(0.4, 0.6, faces);
            ivec2 d = ivec2(gl_FragCoord.xy) & 3;
            int b = ((d.x ^ d.y) & 1) * 8 + (d.y & 1) * 4 + (((d.x ^ d.y) >> 1) & 1) * 2 + ((d.y >> 1) & 1);
            if (gone * 16.0 > float(b) + 0.5) {
                discard;
            }
        }
    }
#endif
#ifdef PLANTS
    const bool road = false;
#else
    // the streets' own normal is that of the triangle, as theirs carries data
    bool road = mat >= STREET && mat <= VERGE;
#endif
    Foot foot = sk_foot(dx, dy);
    vec3 face = vec3(0.0, 1.0, 0.0);
    if (road) {
        face = normalize(cross(dy, dx));
        face = dot(face, view) > 0.0 ? -face : face;
        n = face;
    }
    float spec = 0.0;   // strength of the sun's reflection
    float gloss = 20.0;
    float mirror = 0.0; // share of the sky's reflection
    float glint = 0.0;  // how bright the sun's reflection is: a bright one glows
    float wrap = 0.0;   // light that goes round (leaves, grass)
    float through = 0.0; // light that comes through from behind (leaves and blades against the sun)
    float inner = 0.0; // light scattered inside a crown
    float sheen = 0.0; // grazing velvet sheen on grass
    float ground_ao = 1.0; // micro-cavity occlusion on turf and soil
    vec3 tinge = vec3(1.0); // ... and its colour
    float shaded = 1.0; // of the sunlight that the shadow maps let through
    float outside = 1.0; // the share of the sun beyond their reach
    bool glazed = false; // the inner side of glass bricks
#ifndef PLANTS
    bool glass_out = false; // outdoor opaque glass / fallback car glass (uses gls_env_outdoor + lamp glints)
    float glass_grime = 0.0;
    vec3 glass_room = vec3(0.0);
#endif
    // along the wall (horizontal) and up it, or across a roof and down its slope
    vec2 flat_n = length(n.xz) > 0.02 ? normalize(n.xz) : vec2(1.0, 0.0);
    if (grain > 0 && abs(n.y) > 0.98) {
        float turn = float(255 - grain) * (3.14159265 / 255.0);
        flat_n = vec2(cos(turn), sin(turn));
    }
    float along = dot(w.xz, vec2(-flat_n.y, flat_n.x));
    float up = abs(n.y) > 0.98 ? dot(w.xz, flat_n) : w.y / sqrt(max(1.0 - n.y * n.y, 0.02));

#ifdef PLANTS
    if (mat == 0) {
        // its own colour
#else
#ifdef WALLS
    if (finish != 0) {
        col = rm_finish(finish, col, v_color, along, up, w.y, grain, pixel, spec, gloss);
    } else
#endif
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
        float f = abs(v_normal.y) < 0.3 ? fract(up / 0.80) * 6.0 : fract(up / 0.13); // (a wall's sheets are 2.4 m long)
        col *= 1.0 - s * 0.35 * smoothstep(0.12, 0.0, f);
        col *= 0.88 + 0.24 * lk_noise(vec2(along, up), 1.0);
    } else if (mat == VERGE && v_normal.y > 0.03) {
        // the shoulder of an asphalt road outside the towns: compacted gravel that frays into the ground beneath
        int kind = int(v_normal.y * (127.0 / 8.0) + 0.5);
        n = normalize(mix(face, vec3(0.0, 1.0, 0.0), 0.7));
        col = sk_shoulder(w.xz, kind, foot);
        float t = v_normal.x;
        const mat2 V1 = mat2(2.0, 1.0, -1.0, 2.0);
        const mat2 V2 = mat2(1.0, 1.0, -1.0, 1.0);
        float ragged = t + 0.60 * (lk_noise(V1 * w.xz + 6.0, 1.0) - 0.5)
                         + 0.45 * (lk_noise(V2 * w.xz + 2.0, 4.0) - 0.5) * sk_seen(10.0, foot)
                         + 0.25 * (lk_noise(V1 * w.xz + 13.0, 8.0) - 0.5) * sk_seen(4.0, foot);
        col = mix(col, col * vec3(0.80, 0.72, 0.55), smoothstep(0.35, 0.85, ragged)); // earth towards the grass
        float cover = 1.0 - smoothstep(0.60, 0.92, ragged);
        float tone;
        float stray = sk_stones(w.xz + 0.91, 16.0, 191, 0.30 * (1.0 - t), foot, tone);
#ifdef SAMPLE_MASK
        gl_SampleMask[0] = sk_mask(max(cover, stray));
#endif
    } else if (mat == GROUND || mat == VERGE) {
        if (mat == VERGE) {
            // (nearly as flat ground: the two slopes that meet at a corner would otherwise light as a pit)
            n = normalize(mix(face, vec3(0.0, 1.0, 0.0), 0.8 + 0.2 * v_normal.x));
        }
        // patches, tufts and blades; steep or stony ground keeps its own colour and only gets grain
        float green = clamp((col.g - max(col.r, col.b)) * 14.0, 0.0, 1.0);
        float sand = (1.0 - green) * smoothstep(0.30, 0.45, col.r) * clamp((col.r - col.b) * 5.0 - 0.3, 0.0, 1.0);
        const mat2 R1 = mat2(2.0, 1.0, -1.0, 2.0);
        const mat2 R2 = mat2(1.0, 1.0, -1.0, 1.0);
        const mat2 R3 = mat2(3.0, 1.0, -1.0, 3.0);
        vec2 wp = w.xz + (vec2(lk_noise(w.xz + 17.0, 0.5), lk_noise(w.xz + 43.0, 0.5)) - 0.5) * 0.45;
        vec3 n1 = lk_noised(R1 * wp, 1.0);
        vec2 wp2 = wp + (vec2(n1.x, lk_noise(R2 * wp + 7.0, 2.0)) - 0.5) * 0.14;
        float c = lk_noise(R1 * wp + 11.0, 2.0);
        float d = lk_noise(R2 * wp2, 8.0);
        float e = lk_noise(R3 * wp2 + 3.0, 16.0);
        float s4 = seen(0.06, pixel);
        float s5 = seen(0.016, pixel);
        col = meadow(col, wp, pixel, c);
        // close by, the soft noise gives way to blades, soil and stones with edges (street.glsl)
        float near = clamp(1.9 - foot.major / 2.6, 0.0, 1.0);
        col *= 1.0 + 0.34 * s4 * (d - 0.5) * (1.0 - 0.5 * near) + 0.30 * s5 * (e - 0.5) * (1.0 - 0.7 * near);
        // small stones and fallen bits near the eye
        col *= 1.0 - seen(0.03, pixel) * (0.30 * smoothstep(0.82, 0.96, lk_noise(w.xz + 7.0, 32.0)) - 0.01) * (1.0 - near);
        col = sk_turf(col, w.xz, green, sand, foot);
        // the floor of a wood (grove.rs: floor), brown and dark: needles and bits of leaf lying every way, some of them pale
        float litter = (1.0 - green) * clamp((col.r / max(col.g, 0.001) - 1.05) * 4.0, 0.0, 1.0) * smoothstep(0.50, 0.38, col.r);
        if (litter > 0.0) {
            vec2 needle = vec2(120.0, 30.0);
            float f1 = lk_noise(w.xz * mat2(0.6, 0.8, -0.8, 0.6) * needle, 1.0);
            float f2 = lk_noise(w.xz * mat2(-0.39, 0.92, -0.92, -0.39) * needle + 5.0, 1.0);
            float f3 = lk_noise(w.xz * mat2(-0.99, 0.12, -0.12, -0.99) * needle + 9.0, 1.0);
            float s6 = litter * seen(0.022, pixel);
            col *= 1.0 + s6 * (0.70 * smoothstep(0.66, 0.90, max(f1, max(f2, f3))) - 0.40 * smoothstep(0.42, 0.20, min(f1, min(f2, f3))));
            col = mix(col, col * vec3(1.35, 1.10, 0.85), litter * smoothstep(0.55, 0.80, lk_noise(w.xz + 41.0, 3.0)) * seen(0.33, pixel));
        }
        // the wind's ripples on sand
        col *= 1.0 + 0.065 * sand * seen(0.5, pixel) * sin(dot(w.xz, vec2(9.0, 6.0)) + 7.0 * lk_noise(w.xz, 1.0));
        // band-limited analytical gradients from rotated turf clumps replace the value-offset normal hack
        vec3 n2 = lk_noised(R2 * wp2 + 11.0, 4.0);
        vec3 n3 = lk_noised(R3 * wp2 + 23.0, 8.0);
        vec2 g1 = (n1.yz * R1) * (0.12 * seen(0.5, pixel) / 2.236);
        vec2 g2 = (n2.yz * R2) * (0.10 * seen(0.125, pixel) / 1.414);
        vec2 g3 = (n3.yz * R3) * (0.06 * seen(0.03, pixel) / 3.162);
        vec2 grad = g1 + g2 + g3;
        n = normalize(n - vec3(grad.x, 0.0, grad.y));
        float cav = max(n1.x - (0.6 * n2.x + 0.4 * n3.x), 0.0);
        ground_ao = exp(-0.60 * cav * (0.45 + 0.55 * green) * (0.8 + 0.4 * max(-view.y, 0.0)));
#if defined(LK_TIME) && !defined(PLANTS)
        if (pos.y >= 0.0) {
            float tr_mask = 1.0 - smoothstep(6.2, 7.6, max(abs(v_rel.x), abs(v_rel.z)));
            if (tr_mask > 0.0) {
                float tr_crush = textureLod(u_trample, fract(w.xz * (1.0 / 16.0)), 0.0).b * tr_mask;
                col *= 1.0 - 0.36 * tr_crush;
                col = mix(col, col * vec3(1.08, 0.96, 0.84), 0.35 * tr_crush);
                ground_ao *= 1.0 - 0.24 * tr_crush;
            }
        }
#endif
        if (green > 0.0) {
            wrap = 0.22 * green;
            through = 0.08 * green;
            sheen = 0.30 * green;
        }
        if (mat == VERGE) {
            col = sk_verge(col, w.xz, v_normal.x, foot);
        }
    } else if (mat == STREET) {
        float angle = floor(v_color.g * 255.0 + 0.5) * (3.14159265 / 256.0);
        spec = 0.10;
        gloss = 12.0;
        int kind = int(v_normal.y * (127.0 / 8.0) + 0.5);
        if (kind <= SK_PAVED) {
            col = sk_asphalt(w.xz, (v_color.r * 255.0 - 127.5) / 0.65, vec2(cos(angle), sin(angle)), v_normal.x * 254.0, v_color.b, kind, v_normal.z, foot, spec, gloss);
            spec = min(spec, 0.30); // (the road never glows)
        } else {
            float cover;
            col = sk_loose(w.xz, (v_color.r * 255.0 - 127.5) / 0.65, vec2(cos(angle), sin(angle)), v_normal.x * 254.0, v_color.b, v_normal.z, kind, foot, spec, gloss, cover);
#ifdef SAMPLE_MASK
            gl_SampleMask[0] = sk_mask(cover);
#endif
            // (lit nearly as flat ground, and as soft as it in the rain)
            n = normalize(mix(face, vec3(0.0, 1.0, 0.0), 0.7));
            mat = VERGE;
        }
    } else if (mat == KERB) {
        int kind = int(v_color.b * 255.0 + 0.5);
        float first = (v_color.r * 255.0 - 127.5) / 0.65; // (stored times 0.65: street.rs, ACROSS)
        float angle = floor(v_color.g * 255.0 + 0.5) * (3.14159265 / 256.0);
        vec2 dir = vec2(cos(angle), sin(angle));
        if (kind == SK_RISER || kind == SK_ROAD_RISER) {
            // the face under an edge: darkest at its foot, and never black
            float up_face = v_color.r;
            vec3 base = kind == SK_RISER ? SK_STONE : SK_ASPHALT * 0.9;
            // these edges are a few units high and rounded: lit partly as the ground is, so that they never draw a black line
            n = normalize(mix(face, vec3(0.0, 1.0, 0.0), kind == SK_ROAD_RISER ? 0.9 : 0.5));
            col = base * mix(0.55, kind == SK_RISER ? 0.90 : 1.0, up_face) * (0.88 + 0.24 * lk_noise(w.xz, 4.0));
        } else if (kind == SK_CORNER_MIN || kind == SK_CORNER_MAX) {
            float two = v_normal.y * 254.0;
            col = sk_pavement(w.xz, kind == SK_CORNER_MIN ? min(first, two) : max(first, two), dir, 0.0, foot);
        } else {
            col = sk_pavement(w.xz, abs(first) - v_normal.x * 254.0, dir, kind == SK_PLAIN ? 0.0 : 1.0, foot);
        }
    } else if (mat == PAINT) {
        col = sk_paint(col, w.xz, foot);
    } else if (mat == ASPHALT) {
        float a = lk_noise(w.xz, 0.25);
        float b = lk_noise(w.xz, 2.0);
        float grain = lk_noise(w.xz, 64.0);
        col = mix(col, vec3(dot(col, vec3(0.30, 0.59, 0.11))), 0.75);
        col *= 0.70 + 0.16 * a + 0.12 * b + 0.30 * seen(0.016, pixel) * (grain - 0.5);
        spec = 0.10;
        gloss = 12.0;
#ifdef WALLS
    } else if (mat == GLASS && grain == 253) {
        // fallback for splinters if rendered in the opaque pass (normally routed to P_GLASS)
        vec3 pane_gn = n;
        vec3 tu;
        vec3 tv;
        gls_tangent(pane_gn, tu, tv);
        vec2 g_uv = gls_pane_uv(w, pane_gn, tu, tv);
        glass_grime = gls_grime(g_uv, pixel, rm_kept);
        float g_wet = 0.0;
        float g_rain = 0.0;
#ifdef WEATHER
        g_wet = day.air.x;
        g_rain = day.air.z;
#endif
        n = gls_perturb_normal(n, pane_gn, tu, tv, g_uv, pixel, 0.024, g_wet, g_rain, lk.origin.z);
        col = vec3(0.150, 0.160, 0.145) * (0.55 + 0.8 * mix(lk_noise(vec2(along, up), 16.0), 0.35, rm_kept));
        mirror = clamp((0.08 + 0.65 * pow(1.0 - max(dot(-view, n), 0.0), 4.5)) * (1.0 - 0.30 * glass_grime), 0.05, 0.88);
        spec = mix(1.4, 0.6, glass_grime);
        gloss = mix(180.0, 80.0, glass_grime);
        glass_out = true;
    } else if (mat == GLASS && grain >= 254 && !indoor && abs(v_normal.y) < 0.3) {
        // glass bricks: with the grain 254 their side in the room, which shows the daylight that falls on the other
        glazed = grain == 254;
        col = rm_bricks(col, vec2(along, up), glazed, pixel, spec, gloss, mirror);
#ifdef WEATHER
        if (!glazed && day.air.x > 0.0) {
            spec = max(spec, mix(spec, 1.35, day.air.x));
            gloss = mix(gloss, 140.0, day.air.x);
            mirror = max(mirror, mix(mirror, 0.16 + 0.35 * pow(1.0 - max(dot(-view, n), 0.0), 4.0), day.air.x * 0.6));
        }
#endif
#endif
    } else if (mat == GLASS) {
#ifdef WALLS
        float glass_kept = rm_kept;
        float glass_wave = 0.022;
#else
        float glass_kept = 0.5;
        float glass_wave = 0.008;
#endif
        vec3 pane_gn = n;
        vec3 tu;
        vec3 tv;
        gls_tangent(pane_gn, tu, tv);
        vec2 g_uv = gls_pane_uv(w, pane_gn, tu, tv);
        glass_grime = gls_grime(g_uv, pixel, glass_kept);
        if (indoor) {
            // indoor mirrors, TVs, stove oven glass, lighthouse Fresnel lens: reflect room light, never outdoor sky
            float luma_v = dot(v_color, vec3(0.30, 0.59, 0.11));
            bool is_mirror = luma_v > 0.45;
            n = gls_perturb_normal(n, pane_gn, tu, tv, g_uv, pixel, is_mirror ? 0.004 : 0.006, 0.0, 0.0, lk.origin.z);
            float nv = max(dot(-view, n), 0.0);
            if (is_mirror) {
                col *= 0.35;
                mirror = mix(0.55, 0.85, pow(1.0 - nv, 3.0)) * (1.0 - 0.45 * glass_grime);
                spec = 0.9;
                gloss = 140.0;
            } else {
                col *= 0.20;
                mirror = 0.10 + 0.42 * pow(1.0 - nv, 4.0);
                spec = 1.1;
                gloss = 160.0;
            }
        } else {
            float g_wet = 0.0;
            float g_rain = 0.0;
#ifdef WEATHER
            g_wet = day.air.x;
            g_rain = day.air.z;
#endif
            n = gls_perturb_normal(n, pane_gn, tu, tv, g_uv, pixel, glass_wave, g_wet, g_rain, lk.origin.z);
            float nv = max(dot(-view, n), 0.0);
            col *= 0.08 + 0.14 * glass_grime;
            mirror = clamp((0.11 + 0.79 * pow(1.0 - nv, 4.2)) * (1.0 - 0.28 * glass_grime), 0.07, 0.92);
            spec = mix(1.8, 0.7, glass_grime);
            gloss = mix(240.0, 90.0, glass_grime) + 50.0 * g_wet;
            glass_out = true;
#ifndef THINGS
            if (abs(pane_gn.y) < 0.35) {
                glass_room = gls_room_parallax(view, pane_gn, tu, tv, g_uv, l, pixel);
            }
#endif
        }
    } else if (skin) {
        // Rest position in metres from the helicopter origin.
        vec3 p = (v_color - vec3(32,16,16)) * vec3(0.30,0.20,0.5);
        vec2 q = vec2(p.x + 0.71*p.z, p.y + 0.31*p.z - 0.23*p.x);
        vec2 crossGrain = vec2(p.z - 0.61*p.x, p.y - 0.45*p.z + 0.24*p.x);
        float warp = lk_noise(crossGrain,8.0)-0.5;
        q += warp*0.038;
        float grazing = 1.0 - max(0.0,dot(-view,n));
        float closeUp = seen(0.016, pixel);
        float fleck = (lk_noise(q,64.0)-0.5)*closeUp;
        float mottling = lk_noise(q,4.0) - 0.5;
        float streak = (lk_noise(vec2(q.x, p.y*0.24 + warp*0.06),16.0) - 0.5) * (1.0-abs(n.y));
        float dirt = clamp(0.38 + mottling*0.54 + fleck*0.69 + warp*0.53 + streak*0.32,0.0,1.0);
        if (mat == CARGLASS) {
            col *= 0.44;
            col += vec3(0.047,0.044,0.038) * dirt*dirt;
            mirror = (0.16 + 0.54*pow(grazing,3.0)) * (1.0 - 0.58*dirt);
            gloss = 140.0;
            spec = 0.85;
        } else {
            // Dirt on the belly, chips at the sills, oxidised
            // paint and long rain tracks beneath the window seals.
            float sill = -0.55;
            float wetline = sill + 0.31*mottling + 0.22*fleck + 0.11*streak;
            float grime = 1.0 - smoothstep(wetline-0.12, wetline+0.31, p.y);
            float chips = smoothstep(0.70,0.89,dirt + grime*0.27) * closeUp;
            // The rotor, tyres and rubber trims collect dust without rusting.
            float metal = smoothstep(0.032,0.10,max(col.r,max(col.g,col.b)));
            col *= 0.86 + 0.16*mottling + 0.22*fleck - 0.07*streak + 0.14*warp;
            col = mix(col, vec3(0.105,0.079,0.053), grime*(0.23+0.6*dirt));
            col = mix(col, mix(vec3(0.044,0.029,0.022),vec3(0.24,0.084,0.029),dirt),chips*metal*0.85);
            mirror = (0.033 + 0.22*pow(grazing,4.0)) * (1.0-dirt*0.8) * (1.0-grime);
            gloss = 42.0;
            spec = 0.35*(1.0-dirt);
        }
    } else if (mat == ENAMEL) {
        float nv = max(dot(-view, n), 0.0);
        float under = smoothstep(0.15, -0.55, n.y);
        col *= 1.0 - 0.16 * under;
        mirror = (0.03 + 0.28 * pow(1.0 - nv, 4.0)) * (1.0 - 0.30 * under);
        spec = 0.55;
        gloss = 48.0;
    } else if (mat == CARPAINT) {
        // weathered clearcoat over metallic/enamel paint: subtle downward underbody grime and Schlick Fresnel
        float nv = max(dot(-view, n), 0.0);
        float under = smoothstep(0.15, -0.55, n.y);
        col *= 1.0 - 0.22 * under;
        col *= 0.90 + 0.10 * nv;
        mirror = (0.045 + 0.42 * pow(1.0 - nv, 5.0)) * (1.0 - 0.35 * under);
        spec = 0.85;
        gloss = 140.0;
        wrap = 0.08;
    } else if (mat == TAILLAMP) {
        float nv = max(dot(-view, n), 0.0);
        col *= 0.88;
        mirror = 0.06 + 0.36 * pow(1.0 - nv, 4.0);
        spec = 1.15;
        gloss = 180.0;
    } else if (mat == CARGLASS) {
        // fallback for vehicle/boat glass if rendered in the opaque pass (normally routed to P_GLASS)
        vec3 pane_gn = n;
        vec3 tu;
        vec3 tv;
        gls_tangent(pane_gn, tu, tv);
        vec2 g_uv = gls_pane_uv(w, pane_gn, tu, tv);
        glass_grime = 0.15 + 0.25 * gls_grime(g_uv, pixel, 0.6);
        float g_wet = 0.0;
        float g_rain = 0.0;
#ifdef WEATHER
        g_wet = day.air.x;
        g_rain = day.air.z;
#endif
        n = gls_perturb_normal(n, pane_gn, tu, tv, g_uv, pixel, 0.008, g_wet, g_rain, lk.origin.z);
        float nv = max(dot(-view, n), 0.0);
        col *= vec3(0.14, 0.18, 0.17);
        mirror = 0.18 + 0.62 * pow(1.0 - nv, 4.0);
        spec = 1.25;
        gloss = 240.0;
        glass_out = true;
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
#endif
    } else if (mat == GRASS) {
#ifdef PLANTS
        float tip = v_blade.x;
        float wave_crest = v_blade.y;
#else
        col = meadow(col, w.xz, min(pixel, length(v_rel) * 0.0015), lk_noise(w.xz + 11.0, 4.0));
        float tip = smoothstep(0.03, 0.22, col.g);
        float wave_crest = 0.0;
#endif
        wrap = 0.48;
        through = 0.14 + 0.36 * tip;
        spec = 0.28 * tip * tip;
        gloss = 22.0;
        sheen = 0.24 * tip;
    } else if (mat == LEAF) {
        col = lk_green(col);
        col *= 0.90 + 0.22 * lk_noise(vec2(w.x + 0.7 * w.y, w.z - 0.6 * w.y), 16.0);
        wrap = 0.45;
        through = 0.18;
#ifndef PLANTS
    } else if (mat == CROWN || mat == FARCROWN) {
        // light falls through leaves and from one to the next: the shaded side of a crown is a deep green, not black
        // (no lk_green: that is for the palette's vivid greens, and grove.rs's are muted ones, which it would make vivid. The film curve deepens
        // colours too: so some grey, and more red than blue, the olive of a wood in late summer)
        col = mix(vec3(dot(col, vec3(0.30, 0.59, 0.11))), col, 0.70) * vec3(0.78, 0.65, 0.54);
        tinge = vec3(1.06, 1.04, 0.86);
        col *= 0.92 + 0.20 * lk_noise(vec2(w.x + 0.7 * w.y, w.z - 0.6 * w.y), 4.0);
        if (mat == FARCROWN) {
            // a few smooth faces stand for a crown of thousands of leaves: clumps in the light and gaps in the shade
            vec2 q = vec2(w.x + 0.6 * w.y, w.z - 0.8 * w.y);
            float clumps = 0.6 * lk_noise(q, 1.0) + 0.4 * lk_noise(q + 9.0, 2.0);
            col *= 0.96 + 1.5 * (clumps - 0.5) * clamp(1.6 - 0.8 * pixel, 0.0, 1.0);
        }
        wrap = 0.60;
        through = 0.30;
        inner = 0.75;
        // a crown shades itself: the leaves near by do so in the shadow maps, the stand-in's smooth faces have to be told
        // (so do leaves out of the maps' reach)
        shaded = mat == FARCROWN ? FAR_SUN : 1.0;
        outside = mat == CROWN ? FAR_SUN : 1.0;
    } else if (mat == WOOD) {
        float k = floor(along / 0.09);
        float f = fract(along / 0.09);
        float s = seen(0.09, pixel);
        col *= 1.0 + s * (0.18 * (lk_hash(ivec2(int(k), 3)) - 0.5) - 0.5 * smoothstep(0.90, 0.98, f));
        col *= 0.86 + 0.28 * lk_noise(vec2(along * 8.0, up), 2.0);
    } else if (mat == BARK) {
        float birch = smoothstep(0.30, 0.45, min(col.r, col.b)); // the only bark that is near white: smooth, with dark dashes across it
        float round_it = atan(n.z, n.x); // (`along` runs wild where the normal turns with the trunk)
        float dash = 0.65 * lk_noise(vec2(round_it * 1.1 + w.x, w.y * 40.0), 1.0) + 0.35 * lk_noise(vec2(round_it * 0.6 + w.z, w.y * 5.0), 1.0);
        col *= mix(0.70 + 0.55 * lk_noise(vec2(along * 6.0, up), 4.0), 1.0 - 0.80 * smoothstep(0.66, 0.74, dash) * seen(0.03, pixel), birch);
    } else if (mat == ROCK) {
        vec2 q = vec2(w.x + 0.8 * w.y, w.z + 0.5 * w.y);
        float a = lk_noise(q, 4.0);
        float b = lk_noise(q, 16.0);
        col *= 0.66 + 0.40 * a + 0.26 * seen(0.06, pixel) * b;
        // lichen and moss where rain lies, and grime towards the foot of a side
        float moss = smoothstep(0.52, 0.72, 0.55 * lk_noise(q + 3.0, 2.0) + 0.45 * b) * smoothstep(0.25, 0.75, n.y);
        col = mix(col, vec3(0.115, 0.135, 0.050), 0.65 * moss);
        col *= 0.80 + 0.20 * smoothstep(-0.2, 0.5, n.y);
        n = normalize(n + 0.5 * vec3(a - 0.5, 0.0, b - 0.5));
    } else if (mat == CONCRETE && indoor) {
        // floor tiles of 33 cm in two shades, with their joints
        vec2 q = (abs(n.y) > 0.98 ? vec2(up, along) : w.xz) / 0.11; // (with the house)
        ivec2 c = ivec2(floor(q));
        vec2 f = abs(fract(q) - 0.5);
        float s = seen(0.11, pixel);
        col = mix(col, vec3(dot(col, vec3(0.30, 0.59, 0.11))) * vec3(1.28, 1.24, 1.16), 0.75);
        col *= 1.0 + s * ((((c.x + c.y) & 1) == 0 ? 0.10 : -0.16) + 0.06 * (lk_hash(c) - 0.5));
        col *= 1.0 - 0.35 * line_seen(0.003, pixel) * s * smoothstep(0.478, 0.488, max(f.x, f.y));
        spec = 0.15;
        gloss = 40.0;
    } else if (mat == CONCRETE) {
        vec2 q = abs(n.y) > 0.6 ? w.xz : vec2(along, up);
        col *= 0.82 + 0.22 * lk_noise(q, 1.0) + 0.16 * seen(0.03, pixel) * (lk_noise(q, 32.0) - 0.5);
        if (abs(n.y) > 0.9) { // paths, drives and paving: grit
            float tone;
            float s = sk_stones(w.xz, 32.0, 171, 0.5, foot, tone);
            col *= 1.0 + s * (tone > 0.5 ? 0.28 : -0.30);
        }
    } else if (mat == DIRT) {
        col *= 0.74 + 0.22 * lk_noise(w.xz, 0.25) + 0.16 * lk_noise(w.xz, 2.0) + 0.26 * seen(0.03, pixel) * (lk_noise(w.xz, 32.0) - 0.5);
    } else if (mat >= SKIN && mat <= SHEEN) {
        float rain_wet = 0.0;
#ifdef WEATHER
        if (!indoor) {
            rain_wet = clamp(day.air.x, 0.0, 1.0);
        }
#endif
        lk_person(mat, grain, n, view, l, rain_wet, col, wrap, spec, gloss);
#endif
    }
#ifdef WALLS
    if (grain > 0 && !indoor && abs(v_normal.y) < 0.3 && (mat == SIDING || mat == BRICK || mat == PLASTER || mat == CONCRETE || mat == TILE)) {
        float h = (fract(w.y / OUT_RUN - float(255 - grain) / 255.0 + 0.01) - 0.01) * OUT_RUN;
        col = rm_outside(mat, lk_linear(v_color), col, vec2(along, w.y), h, pixel);
    } else if (!indoor && (mat == SHINGLE && v_normal.y < 0.98 || mat == TILE && v_normal.y < 0.9995)) {
        col = rm_roof(col, vec2(along, up), pixel);
    }
#endif

#ifndef PLANTS
    if (mat == WATER) {
        vec3 c = water(pos, w, view, l, pixel);
        out_color = vec4(lk_haze(c, v_rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w), 0.0);
        return;
    }
    if (mat == GROUND && pos.y < 0.0) {
        // only a lake's bed lies below zero: the ground at the water's edge is the wet sand the water thins to (the water is at -0.015)
        col = mix(col, lk_water_bed(w.xz, pixel), smoothstep(0.001, 0.012, -pos.y));
    }
#endif

    if (indoor && !(mat >= SKIN && mat <= SHEEN)) {
        col = rm_faded(col);
    }
    vec3 gn = road ? face : normalize(v_normal);
    vec3 lit_at = pos;
    if (glazed) {
        n = -n;
        gn = -gn;
        lit_at += gn * 0.16;
    }
#ifdef WEATHER
    float wet = 0.0;
    float snow_wrap = 0.0;
    vec3 snow_shadow_tint = vec3(1.0);
    vec3 snow_sparkle = vec3(0.0);
    if (!indoor && !glazed && day.air.x + day.air.y > 0.0) {
        float before = through;
        wet = wx_surface(mat, w, pos, gn, view, l, length(v_rel), v_rel.xz, pixel, col, n, spec, gloss, mirror, through, snow_wrap, snow_shadow_tint, snow_sparkle);
        float keep_t = before > 0.0 ? through / before : (day.air.y > 0.0 ? 1.0 - day.air.y : 1.0);
        inner *= before > 0.0 ? through / before : 1.0; // no light comes through snow
        sheen *= keep_t;
        wrap = max(wrap, snow_wrap);
    }
#endif
    float nl = dot(n, l);
    float diff = clamp((nl + wrap) / (1.0 + wrap), 0.0, 1.0);
    float cshade = -1.0;
    float sun = 0.0;
    if (diff > 0.0) {
        cshade = CLOUD_SHADE(w, l);
        sun = shaded * sun_shadow(lit_at, gn, clamp(dot(gn, l), 0.0, 1.0), outside) * cshade;
#ifdef LK_TIME
        sun = nt_sun(sun, cshade, indoor);
#endif
    }
    vec3 light = lk_sun(l);
    vec3 around = indoor ? lk_room(n) : lk_ambient(n) * ground_ao;
    // Outdoor sunlit-ground bounce: dim shaded undersides under clouds, lift bounce over lying snow.
    if (!indoor) {
        float bounce_k = max(-n.y, 0.0) * 0.75 + (1.0 - abs(n.y)) * 0.25;
        float shade_b = cshade >= 0.0 ? mix(0.68, 1.12, cshade) : 1.0;
        around *= mix(1.0, shade_b, bounce_k * clamp(l.y * 2.0, 0.0, 1.0));
#ifdef WEATHER
        if (day.air.y > 0.0) {
            around += vec3(0.14, 0.17, 0.21) * (day.air.y * bounce_k * max(l.y, 0.0) * (cshade >= 0.0 ? 0.5 + 0.5 * cshade : 0.8));
        }
#endif
    }
#ifdef WEATHER
    if (!indoor && snow_wrap > 0.0) {
        around *= snow_shadow_tint;
    }
#endif
#ifdef LK_TIME
    if (indoor) {
        around *= 1.0 - 0.65 * smoothstep(5.0, 16.0, length(v_rel)) * (1.0 - day.sun.w); // (as rl_light has it for the houses it knows)
    }
#endif
    // Derive per-material (roughness, F0) for energy-conserving GGX + roughness-aware Sky/Room IBL.
    bool is_foliage = mat == FOLIAGE || mat == GRASS || mat == LEAF || mat == CROWN || mat == FARCROWN;
    float rough = 0.86;
    float f0 = 0.03;
    if (spec > 0.0) {
        float base_r = clamp(pow(2.0 / (gloss + 2.0), 0.35), 0.05, 0.92);
        rough = mix(0.88, base_r, smoothstep(0.08, 0.65, spec));
        f0 = mat == CARPAINT ? 0.05 : mat == GLASS || mat == CARGLASS ? 0.06 : mat == ENAMEL || mat == TAILLAMP ? 0.055 : 0.04;
    } else if (mat == ROCK || mat == BRICK || mat == SIDING || mat == PLASTER || mat == DIRT || mat == GROUND || mat == VERGE) {
        rough = 0.90;
        f0 = 0.025;
    } else if (mat == WOOD || mat == BARK || mat == SHINGLE || mat == CONCRETE) {
        rough = 0.82;
        f0 = 0.032;
    } else if (mat == TILE) {
        rough = 0.58;
        f0 = 0.04;
    }
    vec3 room_spec = vec3(0.0);
#if defined(LK_TIME) && !defined(ROAD) && !defined(PLANTS)
    // in a house that is near, the light of the room, whatever it falls on (the plants of the ground stand in none)
    vec3 room;
    float in_room = glazed ? 0.0 : rl_light(pos, n, view, 0.10 + wrap, rough, f0, room, room_spec);
    if (in_room > 0.0) {
        around = mix(around, room, min(in_room, 1.0));
    }
#endif
    vec3 lit = col * (light * (diff * sun) + around) + room_spec;
#ifdef WEATHER
    if (!indoor && snow_wrap > 0.0 && sun > 0.0) {
        // Forward sun scattering through lying snow when looking toward the low sun.
        float s_fwd = 0.55 * pow(max(dot(view, l), 0.0), 4.0) * (snow_wrap / 0.38);
        lit += col * light * (diff * sun * s_fwd);
    }
#endif
#ifndef PLANTS
    lit += glass_room;
#endif
    if (sheen > 0.0) {
        float grazing = pow(1.0 - max(dot(n, -view), 0.0), 3.0);
        lit += light * vec3(0.30, 0.34, 0.14) * (sheen * grazing * (0.30 + 0.70 * sun) * max(l.y, 0.0));
    }
    if (inner > 0.0) {
        lit += col * tinge * lk_ambient(vec3(0.0, 1.0, 0.0)) * inner;
    }
    if (mirror > 0.0) {
#ifndef PLANTS
        if (indoor && mat == GLASS) {
            lit = mix(lit, gls_env_indoor(view, n, around), mirror);
        } else if (glass_out) {
            lit = mix(lit, gls_env_outdoor(view, n, l, w, glass_grime), mirror);
        } else {
#endif
            vec3 env_m = lk_env_rough(view, n, l, around, rough, indoor);
            if (mat >= CARPAINT && mat <= TAILLAMP) {
                float down = reflect(view, n).y;
                env_m = mix(BELOW, env_m, smoothstep(-0.28, 0.06, down));
            }
            if (mat == GLASS) { // nobody has cleaned it
                env_m = mix(env_m, vec3(dot(env_m, vec3(0.30, 0.59, 0.11))), 0.5) * 0.8;
            }
            lit = mix(lit, env_m, mirror);
#ifndef PLANTS
        }
#endif
    } else if (!is_foliage) {
        float nv = max(dot(-view, n), 0.0);
        float env_f = lk_fresnel(nv, f0) * (1.0 - rough) * (1.0 - rough) * 0.65;
        if (env_f > 0.004) {
            lit += lk_env_rough(view, n, l, around, rough, indoor) * env_f;
        }
    }
    if (through > 0.0) {
        float back = max(dot(view, l), 0.0);
        if (cshade < 0.0) {
            cshade = CLOUD_SHADE(w, l);
        }
        float glow_pow = mat == GRASS ? back * back : back * back * back;
        lit += light * col * (inner > 0.0 ? vec3(1.12, 1.08, 0.72) : vec3(1.08, 1.22, 0.56)) * (through * glow_pow * cshade);
    }
#ifdef PLANTS
    if (mat == GRASS && v_blade.y > 0.0 && sun > 0.0) {
        lit += light * vec3(1.0, 0.96, 0.78) * (0.09 * v_blade.y * v_blade.x * sun);
    }
#endif
    if (spec > 0.0 && sun > 0.0) {
        float ggx = lk_ggx(n, -view, l, rough, f0);
        float boost = mat == CARPAINT ? 1.15 : (mat == GLASS || mat == CARGLASS ? 1.55 : 0.90);
        glint = ggx * sun * boost * mix(0.65, 1.35, clamp(spec, 0.0, 1.2));
        lit += light * glint;
    }
#ifdef WEATHER
    float sp_max = max(snow_sparkle.r, max(snow_sparkle.g, snow_sparkle.b));
    if (sp_max > 0.0 && sun > 0.0) {
        lit += light * snow_sparkle * (sun * 2.1);
        glint = max(glint, sp_max * sun * 2.0);
    }
#endif
    float glow = 0.0;
#if defined(LK_TIME) && !defined(PLANTS)
    if (glass_out) {
        lit += gls_lamp_glints(pos, n, view, mix(140.0, 55.0, glass_grime), wet);
    }
#endif
#ifdef LK_TIME
    lit = nt_surface(lit, col, v_color, n, pos, w, view, wet, mix(36.0, 120.0, wet), mat, indoor, shines, glow);
#endif
    // Exact ambient-to-total ratio stored in alpha so post_compose AO only darkens indirect/sky light.
    float lum_amb = dot(col * around, vec3(0.30, 0.59, 0.11));
    float lum_tot = dot(lit, vec3(0.30, 0.59, 0.11));
    float amb_share = clamp(lum_amb / max(lum_tot, 1.0e-4), 0.04, 1.0);
    amb_share *= (1.0 - smoothstep(0.05, 0.35, glow));
#ifdef PLANTS
    amb_share *= clamp((v_keep.r + v_keep.g + v_keep.b) * 0.333333, 0.0, 1.0);
    out_color = vec4(lit * v_keep + v_air, amb_share);
#else
    // with a sea the water is drawn over this and lets it through (water.frag): what lies under the sea's level has the light of
    // the way through the water already
    vec3 hazed = v_rel; // under the sea the air ends at the surface
    if (lk.origin.w > 0.0 && pos.y < LK_SEA_Y) {
        if (pc.cam_fog_end.y > LK_SEA_Y) {
            hazed *= (LK_SEA_Y - pc.cam_fog_end.y) / min(v_rel.y, -1.0e-4);
        }
        if (cshade < 0.0) {
            cshade = lk_cloud_shade(w, l);
        }
        vec3 falls = lk_sun(l) * (max(l.y, 0.0) * cshade) + lk_ambient(vec3(0.0, 1.0, 0.0));
        float sea_depth = (LK_SEA_Y - pos.y) * 100.0;
        if (mat == GROUND) {
            lit *= lk_sea_bed_tint(w.xz);
        }
        float caust = lk_caustics(w.xz - l.xz * (sea_depth * 0.01 / max(l.y, 0.25)), lk.origin.z, sea_depth, pixel);
        lit += lk_sun(l) * col * vec3(0.58, 0.80, 0.68) * (caust * cshade * max(l.y, 0.0) * 0.72);
        lit = lk_water_under(lit, sea_depth, -view.y, falls);
    }
#if defined(SAMPLE_MASK) && !defined(ROAD)
    // the ground of the farthest chunks gives way to the far pass's, sample by sample (which has written its depth a little under its
    // surface there: far.frag), so that no line runs where the chunks end; the streets and what stands on the ground stay whole
    if (lk.join.y > 0.0 && (mat == GROUND || mat == VERGE || mat == ROCK) && !indoor) {
        float left = 1.0 - smoothstep(lk.join.x, lk.join.y, length(v_rel.xz));
        if (left < 1.0) {
            // (a mask has four steps: a pattern of the pixels goes between them)
            float grain = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715)))) - 0.5;
            gl_SampleMask[0] &= sk_mask(left + 0.24 * grain);
        }
    }
#endif
    amb_share *= (1.0 - lk_haze_share(length(hazed), pc.offset_fog_start.w, pc.cam_fog_end.w));
    out_color = vec4(lk_haze(lit, hazed, l, pc.offset_fog_start.w, pc.cam_fog_end.w), amb_share);
#endif
#ifdef ROAD
    out_color.a = min(length(v_normal), 1.0); // the distant road strips blend over the ground (tree.vert, road.frag)
#endif
}
