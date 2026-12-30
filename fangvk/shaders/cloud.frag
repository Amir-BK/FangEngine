#version 450
#ifdef LOOK
#extension GL_GOOGLE_include_directive : require
#endif
// The cloud layer (FANG_VK_CLOUDS=1, clouds.rs): fair-weather cumulus ray-marched between a flat base and a highest top, drawn over the
// finished scene, and their shadows on the ground. Everything is in renderer units (100 game units, 3 m), y the world's height.
// Four parts: the field (cloud_density, the only thing that samples the noise textures), the scene's depth (scene_depth, the only thing
// that reads it), the march (march, ground_shade) and the compositing (composite). Colours are display-encoded, as in the other scene
// shaders. The output is premultiplied: rgb the light the clouds add, a the share of what is behind that they take away.
// The march stops at the scene's depth, read at every sample: where a pixel holds both near and far surfaces (a silhouette) the sum is
// taken at both and mixed by their share.
// Large frames (CloudPass::look) march the sky at half size: a variant of this shader (LOW, cloud_low.frag in shaders.sh) marches the
// whole of every other ray each way into its own target, without the depth, before the scene's render pass; the full-size pass reads
// that wherever no surface lies within the ray's band of cloud (sky, and ground beyond it) and marches itself only where one does
// (mountainsides, the aeroplane up there), so that geometry stays sharp.
// Above the marched heaps lie two sheets (sheets(): a middle deck of small cells and drawn-out ice far up), each crossed once a ray, and below them
// the clouds' shadows show in the hazy air (shafts(), with the look). How the light goes through a cloud follows Cloud Lab: a few orders of
// scattering that each reach deeper (https://github.com/lovisdotio/cloud-lab at f248776, engine/trace.glsl, MIT, modified; docs/design/sky.md).
// Parameters (clouds.rs CloudPass::look), v[n].xyzw:
//   v[0] camera forward xyz, tan(fov_x / 2)     v[1] right xyz, tan(fov_y / 2)     v[2] up xyz, near     v[3] eye xyz, far
//   v[4] the renderer's origin in the world x z (wrapped), cover, depth samples    v[5] light xyz (unit, to the sun), half size on
//   v[6] fog rgb, the clouds' haze start        v[7] -, -, -, haze end             v[8] base, top, ground shadow strength, time (s)
//   v[9] the scenery's fog start and end, -, - v[10] the sun's colour              v[11] ambient colour at the base   v[12] at the top
//   v[13] the frame's size, the half-size target's size (pixels)

// With the richer look (LOOK; and LK_TIME: with a time of day) the light, the haze and the tone curve are look.glsl's: the march adds up
// linear light and lk_finish encodes it at the end (v[10] to v[12] and the fog's colour are not read). The shadows then are not laid over
// the finished ground here but taken out of its sunlight by the scenery's own shaders, from a map that this shader draws once a frame
// (SHADOW: one period of the field seen along the light; look.glsl lk_cloud_shade).

// ---- the scene's depth (reversed: 1 near, 0 far and where nothing was drawn) ----------------------------------------------------
// Switch points: SINGLE_SAMPLE (shaders.sh) for a 1-sample depth, DEPTH_SAMPLED for a multisampled depth read as a texture instead
// of as the subpass's input attachment (the descriptor at binding 0 then has to be a sampled image, clouds.rs).
#if defined(LOW) || defined(SHADOW)
// the half-size march reads no depth
#elif defined(DEPTH_SAMPLED)
layout(set = 0, binding = 0) uniform sampler2DMS u_depth;
float scene_depth(int i) { return texelFetch(u_depth, ivec2(gl_FragCoord.xy), i).r; }
#elif defined(SINGLE_SAMPLE)
layout(input_attachment_index = 0, set = 0, binding = 0) uniform subpassInput u_depth;
float scene_depth(int i) { return subpassLoad(u_depth).r; }
#else
layout(input_attachment_index = 0, set = 0, binding = 0) uniform subpassInputMS u_depth;
float scene_depth(int i) { return subpassLoad(u_depth, i).r; }
#endif

layout(set = 0, binding = 1) uniform Cloud { vec4 v[14]; } c;
layout(set = 0, binding = 2) uniform sampler2D u_weather; // clouds.rs weather_map: cover, height, the widest cover nearby
layout(set = 0, binding = 3) uniform sampler2D u_noise;   // clouds.rs noise_atlas: 64^3 as 8 x 8 bordered slices
#if !defined(LOW) && !defined(SHADOW)
layout(set = 0, binding = 4) uniform sampler2D u_low;     // the half-size march: rgb light, a transmittance (see main)
#endif

layout(location = 0) in vec2 v_ndc;
layout(location = 0) out vec4 out_color;

#ifdef LOOK
#include "look.glsl"
#endif

// ---- the field --------------------------------------------------------------------------------------------------------------
const float PERIOD = 7680.0;        // the weather map (clouds.rs PERIOD)
const float SHAPE_PERIOD = 480.0;   // the billows: cells of 120, 60 and 30 units
const float LUMP_PERIOD = 160.0;    // the middle lumps: cells of 40, 20 and 10 units
const float DETAIL_PERIOD = 96.0;   // the fine erosion: cells of 12 and 6 units
const float LUMP_FAR = 3600.0;      // the lumps fade out by here
const float DETAIL_FAR = 850.0;     // the fine erosion fades out by here
const float WARP = 110.0;           // units: the billows push the outlines about by up to half of this
const vec2 WIND = vec2(1.6, -0.4);  // units a second, about 5 m/s; clouds.rs wraps the time at a whole number of periods of it
const float CLEAR_REACH = 80.0;     // units round a point that g_clear guarantees are empty (clouds.rs SKIP = 16 texels = 240 u, less wind-shear,
                                    // warp, dual weather sample and filter margin: with more, rays came out of a skip inside a cloud and its rim was a saw)

const float SWING = 100.0;          // units: how far a cloud's own base lies from the common one at most, up or down (base_at, and the sag)

// How many pixels of the frame one of the half-size target is wide: 2, or 3 on the largest frames (clouds.rs low_size).
float low_scale() {
    return floor(c.v[13].x / max(c.v[13].z, 1.0) + 0.5);
}

float g_dist = 0.0; // in: the sample's distance from the eye, for the level of detail (0: everything)
bool g_clear;       // out: there is no cloud within CLEAR_REACH units (horizontally) of the point just asked about
float g_deep;       // out: how far inside the cloud's outline the point is, 0 to 1
float g_crease;     // out: 1 on top of the lumps, 0 in the folds between them
float g_high;       // out: how high up its own column
float g_level;      // out: how high above its own base, 0 to 1 at the highest top
bool g_soft = false; // in: for the way to the sun, a softer edge, so that the shadows on a cloud have no hard rims
float g_field;      // out: the cloud's shape before it is cut off at 0: how close to one a point outside is (at most 0 there)
float g_gap;        // out: how far above or below all that a cloud could reach over this place the point is, units (0: not outside)
bool g_near;        // out: the point is in or close to a cloud's smooth shape: where the march takes short steps

vec4 weather4(vec2 share) {
    return textureLod(u_weather, (fract(share) * 512.0 + 1.0) / 514.0, 0.0);
}

vec3 weather(vec2 p) {
    return weather4(p / PERIOD).rgb;
}

vec3 noise3(vec3 q) {
    q = fract(q) * 64.0;
    float z = q.z - 0.5;
    float z0 = floor(z);
    float f = z - z0;
    int k0 = int(z0 + 64.0) & 63;
    int k1 = (k0 + 1) & 63;
    vec2 xy = q.xy + 1.0;
    vec3 a = textureLod(u_noise, (vec2(float(k0 & 7), float(k0 >> 3)) * 66.0 + xy) / 528.0, 0.0).rgb;
    vec3 b = textureLod(u_noise, (vec2(float(k1 & 7), float(k1 >> 3)) * 66.0 + xy) / 528.0, 0.0).rgb;
    return mix(a, b, f);
}

// The height of the clouds' base over a place (w: moving with the wind). Air of one kind makes its clouds at one height, but no two miles are quite
// alike: it drifts by 150 m either way over some kilometres (whole numbers of waves in a PERIOD), tall clouds hang lower than their neighbours and
// small ones, which are dissolving, higher; `tall` is the map's green.
float drift_at(vec2 w) {
    vec2 a = w * (6.2831853 / PERIOD);
    return c.v[8].x + 28.0 * sin(a.x + a.y + 0.8) + 22.0 * sin(2.0 * a.x - 3.0 * a.y + 2.1);
}

const float DRIFT_SLOPE = 0.10;     // how fast that rises or falls at most, units a unit
const float TALL_LOWERS = 36.0;

float base_at(vec2 w, float tall) {
    return drift_at(w) + TALL_LOWERS * (0.35 - tall);
}

// The density of the cloud, 0 to 1, at a point of the world (x east, y up, z south; x and z may be off by whole multiples of PERIOD)
// at a time in seconds. Cover, base and top come from the parameter block; g_dist and g_clear are its level of detail and its hint.
float cloud_density(vec3 world_pos, float time) {
    g_clear = false;
    g_near = false;
    g_field = -1.0;
    vec2 w = world_pos.xz - WIND * time;
    float span = c.v[8].y - c.v[8].x;
    float drift = drift_at(w);
    // (the lowest and the highest a base can be here, the sag of the underside, and the highest top)
    g_gap = max(drift - 0.65 * TALL_LOWERS - 26.0 - world_pos.y, world_pos.y - (drift + 0.35 * TALL_LOWERS + span));
    if (g_gap > 0.0) {
        return 0.0;
    }
    float threshold = 1.0 - c.v[4].z;
    vec3 here = weather(w);
    if (here.b <= threshold) {
        g_clear = true;
        return 0.0;
    }
    float base = drift + TALL_LOWERS * (0.35 - here.g);
    float h = (world_pos.y - base) / span;
    if (h <= -0.095 || h >= 1.0) {
        return 0.0;
    }
    // altitude wind-shear aligned with WIND (bounded inside CLEAR_REACH so empty-air skips stay exact)
    vec2 w_s = w + vec2(52.0, -13.0) * clamp(h, 0.0, 1.0);
    vec3 q = vec3(w_s.x, world_pos.y, w_s.y);
    vec3 broad = noise3(q / SHAPE_PERIOD);
    // the underside sags, warps and hollows
    h += ((broad.z - 0.5) * (32.0 / 290.0) + (broad.y - 0.5) * (16.0 / 290.0)) * (1.0 - smoothstep(0.05, 0.30, h));
    g_level = clamp(h, 0.0, 1.0);
    if (h <= 0.0) {
        g_near = h > -0.10 || here.r > threshold - 0.25;
        g_field = g_near ? max(h * 5.0, -0.5) : -0.5;
        return 0.0;
    }
    // the map is read a little to one side, by the billows: the outlines wrinkle and the sides are not upright walls
    // (twice, a part of a texel apart: one read alone shows the map's texels as flat faces on the clouds)
    vec2 at = w_s + (broad.yx - 0.5) * WARP;
    vec3 m = g_soft ? weather(at) : 0.5 * (weather(at + vec2(5.2, 2.1)) + weather(at - vec2(5.2, 2.1)));
    // (with little cover the clouds are thin as well as few: measured by the little there is, their edges would be cliffs)
    float s = (m.r - threshold) / max(1.0 - threshold, 0.20);
    // a rim is near before the ray is in it: a long step would jump over a thin one, here in one pixel and there not in the next
    g_near = s > -0.6;
    if (s <= 0.0) {
        g_field = -0.5 + 0.5 * max(s, -1.0);
        return 0.0;
    }
    float tall = clamp(0.10 + 0.14 * s + 0.88 * m.g, 0.14, 1.0);
    float hp = h / tall;
    if (hp >= 1.0) {
        g_near = hp < 1.6;
        g_field = max(-0.5 * hp, -1.0);
        return 0.0;
    }
    g_deep = s;
    g_crease = 0.6;
    g_high = hp;
    // a flat base, a dome above it: the footprint shrinks going up
    float body = smoothstep(0.0, 0.42, s - 0.3 * hp * hp) * (1.0 - smoothstep(0.55, 1.0, hp)) * smoothstep(0.0, 0.09, h);
    if (body <= 0.0) {
        g_field = -0.5;
        return 0.0;
    }
    // the billows bite harder higher up: the base stays flat and whole, the tops and sides are cauliflower
    float bite = mix(0.55, 1.0, smoothstep(0.02, 0.2, h));
    float d = body - (1.0 - smoothstep(0.2, 0.85, broad.x)) * 0.95 * bite;
    g_field = max(d, -0.45);
    if (d <= -0.25) {
        return 0.0;
    }
    // the lumps both eat and add (round 0 on average), so that the edges bulge
    // Resolution-aware distance (identical in LOW and full-res when half/third-res is active, so silhouette pixels match sky pixels).
    float eff_dist = g_dist * (c.v[5].w > 0.5 ? 0.65 * low_scale() : 1.0);
    float lump = 1.0 - smoothstep(0.5 * LUMP_FAR, LUMP_FAR, eff_dist);
    if (lump > 0.0) {
        // (not at the rim of the body, where what they add would be cut off flat)
        float lumps = noise3(q / LUMP_PERIOD).x;
        d += lump * (lumps - 0.52) * 0.95 * bite * (lumps > 0.52 ? min(body * 2.2, 1.0) : 1.0);
        g_crease = mix(0.6, lumps, lump);
    }
    g_field = d;
    if (d <= 0.0) {
        return 0.0;
    }
    float detail = 1.0 - smoothstep(0.45 * DETAIL_FAR, DETAIL_FAR, eff_dist);
    if (detail > 0.0) {
        float fine = noise3(q / DETAIL_PERIOD).y;
        d -= detail * (1.0 - fine) * 0.32 * (1.0 - smoothstep(0.1, 0.55, d));
    }
    // the rim frays into wind-streaked threads, more so high up and where the cloud is thin
    if (lump > 0.0 && d < 0.65 && !g_soft) {
        // (drawn out along the wind, three times as long; every length across the ground divides PERIOD)
        float thread = 0.70 * noise3(vec3((q.x + h * 96.0) / 480.0, q.yz / 160.0)).z;
        float small = 1.0 - smoothstep(380.0, 760.0, eff_dist);
        thread += 0.30 * (small > 0.0 ? mix(0.5, noise3(vec3(q.z / 64.0, (q.x + h * 64.0) / 192.0, q.y / 64.0)).z, small) : 0.5);
        d -= lump * smoothstep(0.30, 0.70, thread) * 0.44 * (1.0 - d / 0.65) * (0.55 + 0.45 * hp);
    }
    g_field = d;
    if (g_soft) {
        return clamp(0.75 * d, 0.0, 0.8);
    }
    // a veil at the rim that thickens slowly inwards; and a small cloud, or the outskirts of a large one, is a veil all through
    return clamp(d * smoothstep(-0.05, 0.75, d) * 1.7, 0.0, 1.0) * mix(0.22, 1.0, smoothstep(0.10, 0.75, s));
}

// ---- the march --------------------------------------------------------------------------------------------------------------
const float EXTINCTION = 0.075;     // per unit at density 1, for the eye
const float SHADING = 0.12;         // and for the light on its way in: a little more, or the thinner clouds have no form
const float T_MAX = 9000.0;         // 27 km: the clouds fade out before it
// The half-size rays are twice as far apart, and their steps longer: about a quarter fewer. On a frame whose sky is marched at half size the
// few pixels marched at full size, where a surface stands in the layer, take the same ones: the cloud beside them has them too.
#ifdef LOW
const float STEP_BASE = 8.0;
const float STEP_GROW = 0.030;
#else
#define STEP_BASE (c.v[5].w > 0.5 ? 8.0 : 6.0)
#define STEP_GROW (c.v[5].w > 0.5 ? 0.030 : 0.022)
#endif
const float REFINE = 0.5;           // inside and at the edge of a cloud the steps are this much shorter
const float STEP_LONG = 36.0;       // no step is longer: far away they jumped over whole small clouds, in one pixel and not the next
const int MAX_STEPS = 480;          // (only rays along the layer come near it; with 200 they ended inside a bank, and it had holes)
const int BISECT = 6;               // (with 3 the skin still lay by the jitter, and a cloud near by had a weave)
const int PEAK = 6;                 // looks for a sliver of cloud between two of the short steps' places
const int MAX_LOOKS = 2400;         // steps and looks together
const int LIGHT_STEPS = 7;
const float THIN_NEAR = 0.07;       // of the density, at the eye: in a cloud one still sees its folds go by, and the aeroplane
const float THIN_FAR = 170.0;       // units: from here on a cloud is as dense as it looks from outside
const float OPAQUE = 0.03;          // the march stops when this little still comes through

float haze(float t, float a, float b) {
    return clamp((t - a) / max(b - a, 1.0), 0.0, 1.0);
}

float henyey(float mu, float g) {
    return (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * mu, 1.5);
}

float extinction(float t) {
    return EXTINCTION * mix(THIN_NEAR, 1.0, smoothstep(0.0, THIN_FAR, t));
}

// The next of the short steps' fixed places after t: every ray has them where steps of REFINE * (STEP_BASE + STEP_GROW * t) from the
// eye would fall, whatever its jitter, so that neighbouring pixels look for a cloud's surface in the same places.
float next_place(float t) {
    float even = (STEP_LONG - STEP_BASE) / STEP_GROW; // from here on they are all as long
    if (t >= even) {
        return even + (floor((t - even) / (STEP_LONG * REFINE) + 0.01) + 1.0) * (STEP_LONG * REFINE);
    }
    float k = floor(log(1.0 + t * (STEP_GROW / STEP_BASE)) / (STEP_GROW * REFINE) + 0.01) + 1.0;
    return min((exp(k * STEP_GROW * REFINE) - 1.0) * (STEP_BASE / STEP_GROW), even);
}

// The stretch of the ray, from the eye on, that lies between the base and the top and short of T_MAX (empty unless x < y).
vec2 slab(vec3 eye, vec3 ray) {
    float base = c.v[8].x - SWING;
    float top = c.v[8].y + SWING;
    float t_in = 0.0;
    float t_out = T_MAX;
    if (abs(ray.y) > 1.0e-5) {
        float a = (base - eye.y) / ray.y;
        float b = (top - eye.y) / ray.y;
        t_in = max(min(a, b), 0.0);
        t_out = min(max(a, b), T_MAX);
    } else if (eye.y <= base || eye.y >= top) {
        t_out = 0.0;
    }
    return vec2(t_in, t_out);
}

// The clouds along the ray from the eye up to t_far: rgb their light, a what they let through; and in near_sum the same up to t_near
// (the same thing unless the pixel is a silhouette). eye is in world coordinates.
vec4 march(vec3 eye, vec3 ray, float t_near, float t_far, out vec4 near_sum) {
    float time = c.v[8].w;
    vec3 light = c.v[5].xyz;
    vec2 band = slab(eye, ray);
    float t_in = band.x;
    float t_out = band.y;
    float t_end = min(t_out, t_far);

    vec3 col = vec3(0.0);
    float through = 1.0;
    near_sum = vec4(0.0, 0.0, 0.0, 1.0);
    bool passed = false;
    if (t_in < t_end) {
        float horiz = max(length(ray.xz), 0.02);
        float mu = dot(ray, light);
        // Per-octave Mie phase: sharper forward silver-lining peak on direct light, widening with each order of scattering.
        float p0 = 0.42 + 0.58 * (0.78 * min(henyey(mu, 0.82), 11.0) + 0.22 * henyey(mu, -0.25));
        float p1 = 0.52 + 0.48 * (0.65 * min(henyey(mu, 0.50), 4.0) + 0.35 * henyey(mu, -0.12));
        float p2 = 0.68 + 0.32 * henyey(mu, 0.20);
        float away = 1.0 - smoothstep(0.0, 0.85, mu);
#ifdef LOOK
        vec3 sun = lk_sun(light) * 0.78;
        vec3 up = lk_ambient(vec3(0.0, 1.0, 0.0));
        vec3 side = lk_ambient(vec3(1.0, 0.0, 0.0));
#ifdef LK_TIME
        vec3 veil = lk_sky(lk_air_way(ray), light);
#else
        vec3 veil = lk_sky(normalize(vec3(ray.x, 0.0, ray.z)), light);
#endif
        vec3 under = mix(mix(side, up, 0.55), veil, 0.12) * 0.80; // the light from around at the base and at the top
        vec3 over = mix(side, up, 0.6) * 0.80;
#endif
        // Coarse steps through empty air (at the same places for all rays: jittered, a thin rim was found in one pixel and not in the next). The first sample near a cloud (in its smooth shape, which is much
        // thicker than a step) goes back one step and looks on in short ones at fixed places; the first of those inside the cloud is
        // followed back to the surface by halving, and the short steps inside start there. So the edge is where it is and not where a
        // long step happened to fall, and there is no grain (there is no history to average over).
        float t = t_in;
        float done = t_in; // what the short steps have summed up to
        float air = t_in;  // the last place found outside
        float air_field = -1.0; // and the field there, and at the one before
        float air2 = t_in;
        float air2_field = -1.0;
        bool fine = false;
        bool inside = false;
        int empty = 0;
        float tau = 0.0;
#ifdef LOOK
        float far_vis = 1.0;
        float sky_col = 0.0;
#endif
        int lit_age = 0; // samples since the ray came into this cloud
        // One loop with one look at the field, whatever the look is for: a step, the search for a sliver or the way back to the surface. (As
        // loops of their own inside the step's they cost half the pass: all the pixels of a group wait for the one that is searching.)
        const int STEP = 0;
        const int SLIVER = 1;
        const int SURFACE = 2;
        const int SUN = 3;  // the way to the sun, in a few growing steps
        int mode = STEP;
        int steps = 0;
        int looks = 0;      // of this search
        float probe = 0.0;  // where the search looks next
        float lo = 0.0;     // what it has narrowed down to
        float hi = 0.0;
        float other = 0.0;  // the sliver's: the look before that still counts, and the field there
        float other_field = 0.0;
        float field = 0.0;
        float sum = 0.0;    // of the way to the sun
        float sun_at = 0.0;
        float sun_len = 0.0;
        float d = 0.0;      // the step's own look
        float deep = 0.0;
        float high = 0.0;
        float level = 0.0;
        float fold = 0.0;
        float dt = 0.0;
        float seg = 0.0;
        float at = 0.0;
        for (int i = 0; i < MAX_LOOKS; i++) {
            if (mode == STEP) {
                if (t >= t_end || steps >= MAX_STEPS) {
                    break;
                }
                steps++;
                dt = min(STEP_BASE + STEP_GROW * t, STEP_LONG);
                float next = !fine ? t + dt : inside ? t + dt * REFINE * min(0.25 * float(lit_age + 1), 1.25) * mix(2.0, 1.0, smoothstep(0.0, THIN_FAR, t)) : // (short at the skin: a thin rim is not stepped over; long close to the eye, where the cloud is thin)
                    next_place(t);
                seg = min(next, t_end) - t;
                at = t + seg * 0.5;
                probe = at;
            }
            vec3 p = eye + ray * (mode == SUN ? at : probe);
            g_soft = mode == SUN;
            g_dist = probe;
            if (g_soft) {
                p += light * (sun_at + 0.5 * sun_len);
                g_dist = max(at, looks < 2 ? DETAIL_FAR : LUMP_FAR); // the shadows need less detail than the outlines
            }
            float look = cloud_density(p, time);
            if (mode == SUN) {
                sum += look * sun_len;
                sun_at += sun_len;
                sun_len *= 1.35; // (growing faster, every step's end showed as a band on a low sun's side)
                looks++;
                if (looks < LIGHT_STEPS && p.y + light.y * 0.87 * sun_len < c.v[8].y + SWING) {
                    continue;
                }
                tau = sum * SHADING;
#ifdef LOOK
                vec3 here = eye + ray * at;
                float span = c.v[8].y - c.v[8].x;
                // Long-range cloud-on-cloud shadows beyond the ~164-unit local sun march, reading the shadow map's vertical column density (u_vol.g)
                // so the sample's own cloud is not double-counted and high sun naturally leaves the cloud layer.
                float far_tau = 0.0;
                vec3 fp1 = here + light * 260.0;
                if (fp1.y < c.v[8].y + SWING) {
                    float w1 = 1.0 - smoothstep(c.v[8].x + 0.45 * span, c.v[8].y + SWING, fp1.y);
                    far_tau += textureLod(u_vol, fract(fp1.xz / PERIOD), 0.0).g * w1;
                }
                vec3 fp2 = here + light * 580.0;
                if (fp2.y < c.v[8].y + SWING) {
                    float w2 = 1.0 - smoothstep(c.v[8].x + 0.45 * span, c.v[8].y + SWING, fp2.y);
                    far_tau += textureLod(u_vol, fract(fp2.xz / PERIOD), 0.0).g * (1.15 * w2);
                }
                far_vis = exp(-far_tau * 0.95);
                sky_col = textureLod(u_vol, fract(here.xz / PERIOD), 0.0).g;
#endif
            }
            if (mode == SURFACE) {
                // halving: hi is in the cloud and lo is not
                if (look > 0.0) {
                    hi = probe;
                } else {
                    lo = probe;
                }
                looks++;
                probe = 0.5 * (lo + hi);
                if (looks == BISECT) {
                    mode = STEP;
                    inside = true;
                    lit_age = 0;
                    t = lo; // (what lies between it and the last step's end was found empty)
                }
                continue;
            }
            if (mode == SLIVER) {
                if (look > 0.0) {
                    mode = SURFACE;
                    looks = 0;
                    lo = air2;
                    hi = probe;
                    probe = 0.5 * (lo + hi);
                    continue;
                }
                // the golden section: of the two looks in the stretch one is also a look of the next, shorter one
                looks++;
                if (looks == 1) {
                    other = probe;
                    other_field = g_field;
                    probe = lo + hi - other;
                    continue;
                }
                if (looks < PEAK) {
                    if ((g_field > other_field) == (probe > other)) {
                        lo = min(probe, other);
                    } else {
                        hi = max(probe, other);
                    }
                    if (g_field > other_field) {
                        other = probe;
                        other_field = g_field;
                    }
                    probe = lo + hi - other;
                    continue;
                }
                // there is none: on, as after a step through air
                mode = STEP;
                done = t + seg;
                air2 = air;
                air2_field = air_field;
                air = at;
                air_field = field;
                if (!passed && done >= t_near) {
                    near_sum = vec4(col, through);
                    passed = true;
                }
                t = done;
                continue;
            }
            if (mode == STEP) {
                d = look * (1.0 - smoothstep(0.7 * T_MAX, T_MAX, at));
                deep = g_deep;
                high = g_high;
                level = g_level;
                fold = 0.62 + 0.38 * smoothstep(0.25, 0.75, g_crease);
                if (g_gap > 0.0 && !fine) {
                    // no cloud reaches here, and none can before the ray is this much farther (not from the short steps: they would end and begin again for ever)
                    seg = max(dt, g_gap / (abs(ray.y) + DRIFT_SLOPE * horiz));
                    fine = false;
                    inside = false;
                } else if (g_clear) {
                    // nothing for some way round: step over it
                    seg = max(dt, CLEAR_REACH / horiz);
                    fine = false;
                    inside = false;
                } else if (d > 0.0 || g_near) {
                    if (!fine) {
                        fine = true;
                        empty = 0;
                        inside = false;
                        t = max(at - dt, 0.0);
                        t = max(next_place(max(t - 1.5 * REFINE * dt, 0.0)), done); // (on one of the fixed places: from a jittered one the first look differs from pixel to pixel)
                        air = t;
                        air2 = t;
                        air_field = -1.0;
                        air2_field = -1.0;
                        continue;
                    }
                    empty = 0;
                    field = g_field;
                    if (d > 0.0 && !inside) {
                        mode = SURFACE;
                        looks = 0;
                        lo = air;
                        hi = at;
                        probe = 0.5 * (lo + hi);
                        continue;
                    }
                    if (d <= 0.0 && !inside && air_field > -0.45 && air_field >= air2_field && air_field >= field) {
                        // the ray came nearest to a cloud round the last place and is going away from it: does it cut a sliver off in between?
                        // (without this look slivers thinner than a step came and went, and the rim was a stack of shells)
                        mode = SLIVER;
                        looks = 0;
                        lo = air2;
                        hi = at;
                        probe = mix(lo, hi, 0.382);
                        continue;
                    }
                    done = t + seg;
                    if (d <= 0.0) {
                        air2 = inside ? at : air;
                        air2_field = inside ? -1.0 : air_field;
                        air = at;
                        air_field = field;
                        inside = false;
                        if (!passed && done >= t_near) {
                            near_sum = vec4(col, through);
                            passed = true;
                        }
                        t = done;
                        continue;
                    }
                    // the way to the sun is found at every sample of the skin, and at every third one farther in
                    if (lit_age < 3 || lit_age % 3 == 2) {
                        mode = SUN;
                        looks = 0;
                        sum = 0.0;
                        sun_at = 0.0;
                        sun_len = 8.0;
                        lit_age++;
                        continue;
                    }
                    lit_age++;
                } else if (fine) {
                    done = t + seg;
                    inside = false;
                    air2 = at;
                    air = at;
                    air_field = -1.0;
                    air2_field = -1.0;
                    empty++;
                    if (empty > 4) {
                        fine = false;
                    }
                }
                if (!(d > 0.0 && inside)) {
                    if (!passed && t + seg >= t_near) {
                        near_sum = vec4(col, through);
                        passed = true;
                    }
                    t += seg;
                    continue;
                }
            }
            // a sample inside a cloud: its light
            mode = STEP;
            // the light straight from the sun, and what has been scattered a few, some and many times: each reaches deeper than the last
            // (and turns a little blue on the way, as shade under an open sky does)
            float o0 = 0.52 * p0 * exp(-tau);
            float o1 = 0.36 * p1 * exp(-0.38 * tau);
            float o2 = 0.18 * p2 * exp(-0.10 * tau);
            float o3 = 0.05 * exp(-0.034 * tau);
#ifdef LOOK
            o0 *= far_vis;
            o1 *= far_vis;
            o2 *= mix(1.0, far_vis, 0.40);
            o3 *= mix(1.0, far_vis, 0.20);
#endif
            vec3 e = vec3(o0 + o1) + vec3(0.70, 0.96, 1.55) * (o2 + o3);
            // Beer-Powder dark-edge relief when looking away from the sun; eased out towards it so silver linings stay bright
            float powder = 1.0 - exp(-2.2 * tau);
            float eff_fold = mix(fold, mix(0.84, 1.0, fold), 0.45);
            e *= mix(1.0, 0.32 + 1.25 * powder, 0.62 * away) * eff_fold;
            float h = level;
#ifdef LOOK
            float occ = max(deep, sky_col);
            float open = mix(exp(-2.0 * occ * (1.0 - high)), 1.0, 0.22);
            vec3 ground_albedo = vec3(0.42, 0.35, 0.22);
#ifdef LK_TIME
            if (day.air.y > 0.0) {
                ground_albedo = mix(ground_albedo, vec3(0.55, 0.58, 0.62), day.air.y);
            }
#endif
            vec3 bounce = (lk_ambient(vec3(0.0, -1.0, 0.0)) * 0.28 + ground_albedo * sun * (0.26 * smoothstep(0.0, 0.35, light.y)))
                * (1.0 - smoothstep(0.0, 0.50, h)) * (0.45 + 0.55 * (1.0 - sky_col));
            vec3 ambient = mix(under, over, smoothstep(0.0, 0.55, h)) * (1.1 - 0.2 * d) * open * eff_fold + bounce;
#else
            float open = mix(exp(-2.2 * deep * (1.0 - high)), 1.0, 0.30); // how much of the sky this place sees
            vec3 ambient = mix(c.v[11].rgb, c.v[12].rgb, smoothstep(0.0, 0.55, h));
            // thin stuff glows, thick is grey: what gives the flat base its form
            ambient *= (1.1 - 0.2 * d) * open * eff_fold;
#endif
#ifdef LOOK
#ifdef LK_TIME
            float far_off = lk_haze_share(at, c.v[6].w, c.v[7].w);
            if (day.haze.x > 0.0) {
                far_off += (1.0 - far_off) * wx_haze(ray, at);
            }
            vec3 lit = mix(ambient + sun * e, veil, far_off);
#else
            vec3 lit = mix(ambient + sun * e, veil, lk_haze_share(at, c.v[6].w, c.v[7].w));
#endif
#else
            vec3 lit = ambient + c.v[10].rgb * (e * 0.50);
            lit = mix(lit, c.v[6].rgb, 0.92 * haze(at, c.v[6].w, c.v[7].w));
#endif
            float keep = exp(-d * extinction(at) * seg);
            if (!passed && t + seg >= t_near) {
                float part = exp(-d * extinction(at) * max(t_near - t, 0.0));
                near_sum = vec4(col + lit * (through * (1.0 - part)), through * part);
                passed = true;
            }
            col += lit * (through * (1.0 - keep));
            through *= keep;
            if (through < OPAQUE) {
                break;
            }
            t += seg;
        }
        g_soft = false;
    }
#ifdef LOOK
    // linear HDR: keep radiance proportional to transmittance (1 - through)
    vec3 shown = col / max(1.0 - through, 1.0e-3);
    vec3 near_shown = near_sum.rgb / max(1.0 - near_sum.a, 1.0e-3);
#ifdef LK_TIME
    shown = wx_misted(shown, ray, t_in, light);
    near_shown = wx_misted(near_shown, ray, t_in, light);
#endif
#endif
    // the last little bit of transparency goes (the march stopped there)
    through = max(through - OPAQUE, 0.0) / (1.0 - OPAQUE);
    if (passed) {
        near_sum.a = max(near_sum.a - OPAQUE, 0.0) / (1.0 - OPAQUE);
    } else {
        near_sum = vec4(col, through);
#ifdef LOOK
        near_shown = shown;
#endif
    }
#ifdef LOOK
    near_sum.rgb = near_shown * (1.0 - near_sum.a);
    col = shown * (1.0 - through);
#endif
    return vec4(col, through);
}

#ifndef SHADOW
// ---- the sheets above the heaps -------------------------------------------------------------------------------------------------
const float DECK_Y = 800.0;                // the middle deck: 2,400 m
const float ICE_Y = 2400.0;                // the ice: 7,200 m
const vec2 DECK_WIND = vec2(2.0, -0.8);    // units a second: whole PERIODs in clouds.rs's TIME_PERIOD, as WIND is
const vec2 ICE_WIND = vec2(4.0, -2.0);
const float EARTH = 2.12e6;                // its radius, units: far off a sheet comes down to the horizon

// How far off the ray crosses a sheet `rise` above the eye (below it: less than 0); less than 0 if it does not.
float crossing(float rise, float y) {
    if (rise > 0.0) {
        return y > -0.002 ? 2.0 * rise / (y + sqrt(y * y + 2.0 * rise / EARTH)) : -1.0;
    }
    return y < -0.004 ? rise / y : -1.0;
}

vec3 sheet_light(vec3 ray, float bright, float glow_share) {
    vec3 light = c.v[5].xyz;
    float mu = max(dot(ray, light), 0.0);
    float ahead = 0.62 + 0.9 * pow(mu, 6.0) + 1.6 * pow(mu, 48.0); // thin cloud shines round the sun
#ifdef LOOK
    vec3 up = lk_ambient(vec3(0.0, 1.0, 0.0));
    vec3 lit = lk_sun(light) * (0.62 * bright * ahead) + mix(up, lk_ambient(vec3(1.0, 0.0, 0.0)), 0.5) * 0.85;
#ifdef LK_TIME
    // the sun goes down later up there: when it is gone below, its colour still lies on them
    float low = 1.0 - smoothstep(0.02, 0.30, abs(day.sun.y));
    float side = 0.35 + 0.65 * max(dot(ray, day.sun.xyz), 0.0);
    lit += day.glow.rgb * vec3(1.0, 0.85, 0.95) * (glow_share * low * side * bright);
    lit = wx_misted(lit, ray, 1.0e5, light);
#endif
    return lit;
#else
    return c.v[12].rgb * 0.62 + c.v[10].rgb * (0.36 * bright * min(ahead, 1.2));
#endif
}

// Under bad weather there is no sun to see on what lies above it: through a gap one sees grey.
float sheet_seen(float eye_y) {
#ifdef LK_TIME
    return 1.0 - day.air.w * (1.0 - smoothstep(270.0, 400.0, eye_y)); // the heights of weather.rs's CLOUD_TOPS
#else
    return 1.0;
#endif
}

// One sheet as the clouds are: rgb its light, weighed, a what it lets through.
vec4 sheet_shown(vec3 lit, float cover) {
#ifdef LOOK
    return vec4(lit * cover, 1.0 - cover);
#else
    return vec4(min(lit, vec3(1.0)) * cover, 1.0 - cover);
#endif
}

// How much clearer than a usual fair day it is, 0 to 1 (no heaps at all).
float few() {
    return 1.0 - clamp(c.v[4].z / 0.24, 0.0, 1.0);
}

float deck_field(vec2 q, float far_off) {
    // the cells, and a third as large ones in them, turned: whole numbers keep the period
    float a = weather4(q / PERIOD).a;
    float b = weather4(vec2(3.0 * q.x + q.y, 3.0 * q.y - q.x) / PERIOD).a;
    return mix(0.62 * a + 0.38 * b, a, far_off);
}

float sheet_foot(float t, float ray_y) {
    float py = c.v[5].w > 0.5 ? max(c.v[13].w, 1.0) : max(c.v[13].y, 1.0);
    return t * (2.0 * c.v[1].w / py) / max(abs(ray_y), 0.08);
}

vec4 deck(vec3 eye, vec3 ray, float t) {
    vec2 q = eye.xz + ray.xz * t - DECK_WIND * c.v[8].w;
    float foot = sheet_foot(t, ray.y);
    float far_off = max(smoothstep(2200.0, 6500.0, t), smoothstep(6.0, 22.0, foot));
    float n = deck_field(q, far_off);
    float from = mix(0.60, 0.30, clamp((c.v[4].z - 0.3) / 0.6, 0.0, 1.0)); // bad weather closes it too
    from += 0.22 * few();
    float edge = mix(0.26, 0.38, smoothstep(16.0, 64.0, foot));
    float body = smoothstep(from, from + edge, n);
    if (body <= 0.0) {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    vec3 light = c.v[5].xyz;
    float to_sun = deck_field(q + light.xz * (26.0 / max(light.y, 0.3)), far_off);
    float bright = clamp(0.80 + 2.4 * (n - to_sun) - 0.25 * body, 0.35, 1.2);
    float cover = 1.0 - exp(-body * 1.5 / max(abs(ray.y), 0.25));
    cover *= (1.0 - smoothstep(7000.0, 16000.0, t)) * smoothstep(0.0, 70.0, abs(eye.y - DECK_Y));
    return sheet_shown(sheet_light(ray, bright, 0.20), cover * 0.80 * sheet_seen(eye.y));
}

vec4 ice(vec3 eye, vec3 ray, float t) {
    vec2 q = (eye.xz + ray.xz * t - ICE_WIND * c.v[8].w) / PERIOD;
    // long one way and narrow the other, bent by a broad noise; every row is of whole numbers, which keeps the period
    vec2 s = vec2(2.0 * q.x + q.y, 2.0 * q.y - q.x);
    vec3 broad = noise3(vec3(q.x, 0.31, q.y));
    float bend = (broad.z - 0.5) * 0.30;
    float strands = noise3(vec3(s.x * 0.0 + q.x + bend, s.y + bend * 0.6, 0.62)).z;
    float threads = noise3(vec3(s.x + 1.5 * bend, 5.0 * s.y + 2.2 * bend, 0.17)).z;
    float hairs = noise3(vec3(2.0 * s.x + 3.0 * bend, 14.0 * s.y + 5.0 * bend, 0.83)).z;
    float foot = sheet_foot(t, ray.y);
    float hair_w = (1.0 - smoothstep(4000.0, 11000.0, t)) * (1.0 - smoothstep(5.0, 16.0, foot));
    float thread_w = (1.0 - smoothstep(8500.0, 22000.0, t)) * (1.0 - smoothstep(14.0, 44.0, foot));
    float n = 0.50 * strands + 0.32 * mix(0.5, threads, thread_w) + 0.18 * mix(0.5, hairs, hair_w);
    float body = smoothstep(0.44, 0.86, n) * smoothstep(0.46, 0.72, broad.z + 0.12 * strands);
#ifdef LOOK
    float cover = body * 0.28 * (1.0 - 0.7 * few()) * (1.0 - smoothstep(20000.0, 46000.0, t)) * smoothstep(0.0, 200.0, abs(eye.y - ICE_Y));
#else
    float cover = body * 0.60 * (1.0 - 0.7 * few()) * (1.0 - smoothstep(20000.0, 46000.0, t)) * smoothstep(0.0, 200.0, abs(eye.y - ICE_Y));
#endif
    return sheet_shown(sheet_light(ray, 1.0, 0.34), cover * sheet_seen(eye.y));
}

vec4 over(vec4 front, vec4 back) {
    return vec4(front.rgb + front.a * back.rgb, front.a * back.a);
}

// Where the ray meets the first cloud of any layer and where it leaves the last (empty unless x < y).
vec2 all_bands(vec3 eye, vec3 ray) {
    vec2 band = slab(eye, ray);
    if (band.x >= band.y) {
        band = vec2(1.0e8, 0.0);
    }
    float a = crossing(DECK_Y - eye.y, ray.y);
    float b = crossing(ICE_Y - eye.y, ray.y);
    if (a > 0.0) {
        band = vec2(min(band.x, a - 1.0), max(band.y, a));
    }
    if (b > 0.0) {
        band = vec2(min(band.x, b - 1.0), max(band.y, b));
    }
    return band;
}

// Whether no heap lies behind the surface at t either, so that what the whole ray meets lies before it: it goes down there, under the lowest
// base over that place, and the bases cannot come down to it before the ray leaves the layer.
bool under_all(vec3 eye, vec3 ray, float t) {
    if (ray.y > -1.0e-3 || t > 1.0e8) {
        return false;
    }
    vec3 p = eye + ray * t;
    float gap = drift_at(p.xz - WIND * c.v[8].w) - 0.65 * TALL_LOWERS - 26.0 - p.y;
    float left = max(p.y - (c.v[8].x - SWING), 0.0) / -ray.y; // to the end of the layer
    return gap > left * max(DRIFT_SLOPE * length(ray.xz) + ray.y, 0.0);
}

// All the layers along the ray, as march() gives the heaps alone.
vec4 march_all(vec3 eye, vec3 ray, float t_near, float t_far, out vec4 near_sum) {
    vec4 far_sum = march(eye, ray, t_near, t_far, near_sum);
    float a = crossing(DECK_Y - eye.y, ray.y);
    float b = crossing(ICE_Y - eye.y, ray.y);
    // from the farthest to the nearest: going up the ice is behind, going down in front
    if (a > 0.0 && a < t_far && (ray.y > 0.0 ? far_sum.a > 0.004 : true)) {
        vec4 s = deck(eye, ray, a);
        bool before = eye.y > DECK_Y;
        far_sum = before ? over(s, far_sum) : over(far_sum, s);
        if (a < t_near) {
            near_sum = before ? over(s, near_sum) : over(near_sum, s);
        }
    }
    if (b > 0.0 && b < t_far && far_sum.a > 0.004) {
        vec4 s = ice(eye, ray, b);
        bool before = eye.y > ICE_Y;
        far_sum = before ? over(s, far_sum) : over(far_sum, s);
        if (b < t_near) {
            near_sum = before ? over(s, near_sum) : over(near_sum, s);
        }
    }
    return far_sum;
}

#ifdef LOOK
// The clouds' shadows in the hazy air under them, seen towards the light: x how much light they add to the pixel, y how much they take.
const int SHAFT_STEPS = 10;
vec2 shafts(vec3 eye, vec3 ray, float t_far, float jitter) {
    vec3 light = c.v[5].xyz;
    float base = c.v[8].x;
    float mu = max(dot(ray, light), 0.0);
    float strong = (0.10 + 0.90 * mu * mu * mu) * smoothstep(0.05, 0.16, light.y) * (1.0 - smoothstep(0.45, 0.80, light.y));
#ifdef LK_TIME
    strong *= day.key.w * (1.0 - day.air.w);
#endif
    if (strong <= 0.01 || eye.y >= base || c.v[4].z <= 0.0) {
        return vec2(0.0);
    }
    float len = min(t_far, 2600.0);
    if (ray.y > 0.0) {
        len = min(len, (base - eye.y) / ray.y);
    }
    float seen = 0.0;
    for (int i = 0; i < SHAFT_STEPS; i++) {
        vec3 p = eye + ray * (len * (float(i) + jitter) / float(SHAFT_STEPS));
        vec2 q = p.xz + light.xz * ((base - p.y) / light.y);
        seen += 1.0 - textureLod(u_vol, fract(q / PERIOD), 0.0).r;
    }
    float more = seen / float(SHAFT_STEPS) - 0.78;
    strong *= 1.0 - exp(-len / 1100.0);
    return vec2(max(more, 0.0) * 0.9, max(-more, 0.0) * 0.55) * strong;
}
#endif
#endif

// How much of the light on the ground at p (world coordinates) the clouds between it and the sun take away.
float ground_shade(vec3 p) {
    vec3 light = c.v[5].xyz;
    float base = c.v[8].x;
    if (light.y <= 0.08 || p.y >= base) {
        return 0.0;
    }
    float span = 0.45 * (c.v[8].y - base);
    float sum = 0.0;
    for (int j = 0; j < 3; j++) {
        float y = base + span * (float(j) + 0.5) / 3.0;
        g_dist = LUMP_FAR; // the broad shapes only
        sum += cloud_density(p + light * ((y - p.y) / light.y), c.v[8].w);
    }
    return c.v[8].z * (1.0 - exp(-sum * (span / 3.0) * SHADING * 0.6));
}

// ---- the compositing --------------------------------------------------------------------------------------------------------
// The pixel's output from the marched sums (rgb light, a transmittance) of its near and far surfaces and the ground's shade, which
// lies behind the clouds. To be blended colour = out.rgb + behind * (1 - out.a).
vec4 composite(vec4 far_sum, vec4 near_sum, float near_share, float shade) {
    vec4 sum = mix(far_sum, near_sum, near_share);
#ifdef LOOK
    return vec4(sum.rgb, 1.0 - sum.a * (1.0 - shade));
#else
    return vec4(min(sum.rgb, vec3(1.0)), 1.0 - sum.a * (1.0 - shade));
#endif
}

// The unit ray through a point of the frame in normalised device coordinates.
vec3 ray_at(vec2 ndc) {
    return normalize(c.v[0].xyz + (ndc.x * c.v[0].w) * c.v[1].xyz - (ndc.y * c.v[1].w) * c.v[2].xyz);
}

// interleaved gradient noise: the same offset in a pixel every frame (there is no history to average over)
float jitter_here() {
    return fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
}

#ifdef SHADOW
// A pixel of the map is a place on the plane of the base, one period of the field in all: r what the lower part of the clouds along the
// light through it takes of the sun, g what they hide of the sky from straight below.
void main() {
    vec2 q = gl_FragCoord.xy * (PERIOD / 1024.0);
    vec3 light = c.v[5].xyz;
    vec2 lean = light.xz / max(light.y, 0.08);
    float base = c.v[8].x;
    float span = 0.45 * (c.v[8].y - base);
    float sum = 0.0;
    float above = 0.0;
    for (int j = 0; j < 3; j++) {
        float up = span * (float(j) + 0.5) / 3.0;
        g_dist = LUMP_FAR; // the broad shapes only
        // (from the cloud's own base up, along the light through this place on the common one)
        float own = base_at(q - WIND * c.v[8].w, weather(q - WIND * c.v[8].w).g) + up;
        vec2 to = lean * (own - base);
        sum += cloud_density(vec3(q.x + to.x, own, q.y + to.y), c.v[8].w);
        above += cloud_density(vec3(q.x, own, q.y), c.v[8].w);
    }
    float k = (span / 3.0) * SHADING * 0.6;
    out_color = vec4(1.0 - exp(-sum * k), 1.0 - exp(-above * k), 0.0, 1.0);
}
#elif defined(LOW)
// A pixel of the half-size target stands for the four (or nine) of the frame round its centre; its ray runs through the whole band.
void main() {
    vec3 ray = ray_at(gl_FragCoord.xy * (2.0 * low_scale()) / c.v[13].xy - 1.0);
    vec3 origin = vec3(c.v[4].x, 0.0, c.v[4].y);
    vec4 near_sum;
    out_color = march_all(c.v[3].xyz + origin, ray, 1.0e9, 1.0e9, near_sum);
}
#else
void main() {
    vec3 fwd = c.v[0].xyz;
    vec3 ray = ray_at(v_ndc);
    vec3 eye = c.v[3].xyz;
    float near = c.v[2].w;
    float far = c.v[3].w;

    // the surfaces in this pixel, as distances along the ray. No depth is the sky, except below the horizon, where it can only be
    // ground that wrote none (the ring round the chunk view): the plain.
    int samples = int(c.v[4].w);
    float along = dot(ray, fwd);
    float ts[8];
    float t_near = 1.0e9;
    float t_far = 0.0;
    for (int i = 0; i < samples; i++) {
        float d = scene_depth(i);
        float t = 1.0e9;
        if (d > 0.0) {
            t = near * far / ((near + d * (far - near)) * along);
        } else if (ray.y < -0.02) {
            t = max(eye.y, 1.0) / -ray.y;
        }
        ts[i] = t;
        t_near = min(t_near, t);
        t_far = max(t_far, t);
    }
    float near_share = 0.0;
    float solid = 0.0; // the share of the pixel that is geometry
    float split = 0.5 * (t_near + t_far);
    bool edge = t_far > t_near * 1.03 + 1.0;
    for (int i = 0; i < samples; i++) {
        if (edge && ts[i] < split) {
            near_share += 1.0;
        }
        if (ts[i] < 1.0e8) {
            solid += 1.0;
        }
    }
    near_share /= float(samples);
    solid /= float(samples);

    vec3 origin = vec3(c.v[4].x, 0.0, c.v[4].y);
    vec4 near_sum;
    vec4 far_sum;
    vec2 band = all_bands(eye + origin, ray);
    // is there a surface within the cloud band of this ray?
    bool far_past = t_far >= band.y || under_all(eye + origin, ray, t_far);
    bool near_past = t_near >= band.y || (edge && under_all(eye + origin, ray, t_near));
    bool within = (t_far > band.x && !far_past) || (edge && t_near > band.x && !near_past);
    // The half-size march went all the way along this ray and its neighbours: if it met nothing there is nothing before the surface either
    // (a mountain that stands in the layer fills the frame with such pixels).
    bool none = false;
    if (c.v[5].w > 0.5 && within) {
        vec2 mid = gl_FragCoord.xy / low_scale();
        float a = min(textureLod(u_low, (mid + vec2(-0.75, -0.75)) / c.v[13].zw, 0.0).a, textureLod(u_low, (mid + vec2(0.75, -0.75)) / c.v[13].zw, 0.0).a);
        a = min(a, min(textureLod(u_low, (mid + vec2(-0.75, 0.75)) / c.v[13].zw, 0.0).a, textureLod(u_low, (mid + vec2(0.75, 0.75)) / c.v[13].zw, 0.0).a));
        none = a > 0.999;
    }
    if (none) {
        far_sum = vec4(0.0, 0.0, 0.0, 1.0);
        near_sum = far_sum;
    } else if (c.v[5].w > 0.5 && !within) {
        // each sum is the whole band (from the half-size march) or nothing
        vec4 low = textureLod(u_low, gl_FragCoord.xy / (low_scale() * c.v[13].zw), 0.0);
        bool some = band.x < band.y;
        far_sum = some && far_past ? low : vec4(0.0, 0.0, 0.0, 1.0);
        near_sum = !edge ? far_sum : some && near_past ? low : vec4(0.0, 0.0, 0.0, 1.0);
    } else {
        far_sum = march_all(eye + origin, ray, edge ? t_near : 1.0e9, t_far, near_sum);
    }

    float shade = 0.0;
#ifndef LOOK
    if (solid > 0.0 && t_near < T_MAX) {
        shade = ground_shade(eye + origin + ray * t_near) * solid * (1.0 - haze(t_near, c.v[9].x, c.v[9].y));
    }
#endif
    out_color = composite(far_sum, near_sum, near_share, shade);
#ifdef LOOK
    vec2 beams = shafts(eye + origin, ray, mix(t_far, t_near, near_share), jitter_here());
    if (beams.x + beams.y > 0.0) {
        // the air lies in front of the clouds and of the scene alike
        float keep = 1.0 - beams.y - 0.5 * beams.x;
        out_color.rgb = out_color.rgb * keep + lk_sun(c.v[5].xyz) * beams.x * 0.22;
        out_color.a = 1.0 - (1.0 - out_color.a) * keep;
    }
#endif
}
#endif
