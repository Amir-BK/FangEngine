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
const float DETAIL_FAR = 1100.0;    // the fine erosion fades out by here
const float WARP = 110.0;           // units: the billows push the outlines about by up to half of this
const vec2 WIND = vec2(1.6, -0.4);  // units a second, about 5 m/s; clouds.rs wraps the time at a whole number of periods of it
const float CLEAR_REACH = 120.0;    // units round a point that g_clear guarantees are empty (the blue channel's 12 texels less the warp)

float g_dist = 0.0; // in: the sample's distance from the eye, for the level of detail (0: everything)
bool g_clear;       // out: there is no cloud within CLEAR_REACH units (horizontally) of the point just asked about
bool g_near;        // out: the point is in or close to a cloud's smooth shape, before the lumps: where the march takes short steps

vec3 weather(vec2 p) {
    return textureLod(u_weather, (fract(p / PERIOD) * 512.0 + 1.0) / 514.0, 0.0).rgb;
}

vec2 noise3(vec3 q) {
    q = fract(q) * 64.0;
    float z = q.z - 0.5;
    float z0 = floor(z);
    float f = z - z0;
    int k0 = int(z0 + 64.0) & 63;
    int k1 = (k0 + 1) & 63;
    vec2 xy = q.xy + 1.0;
    vec2 a = textureLod(u_noise, (vec2(float(k0 & 7), float(k0 >> 3)) * 66.0 + xy) / 528.0, 0.0).rg;
    vec2 b = textureLod(u_noise, (vec2(float(k1 & 7), float(k1 >> 3)) * 66.0 + xy) / 528.0, 0.0).rg;
    return mix(a, b, f);
}

// The density of the cloud, 0 to 1, at a point of the world (x east, y up, z south; x and z may be off by whole multiples of PERIOD)
// at a time in seconds. Cover, base and top come from the parameter block; g_dist and g_clear are its level of detail and its hint.
float cloud_density(vec3 world_pos, float time) {
    g_clear = false;
    g_near = false;
    float base = c.v[8].x;
    float h = (world_pos.y - base) / (c.v[8].y - base);
    vec2 w = world_pos.xz - WIND * time;
    float threshold = 1.0 - c.v[4].z;
    if (weather(w).b <= threshold) {
        g_clear = true;
        return 0.0;
    }
    if (h <= 0.0 || h >= 1.0) {
        return 0.0;
    }
    vec3 q = vec3(w.x, world_pos.y, w.y);
    vec2 broad = noise3(q / SHAPE_PERIOD);
    // the map is read a little to one side, by the billows: the outlines wrinkle and the sides are not upright walls
    vec3 m = weather(w + (broad.yx - 0.5) * WARP);
    float s = (m.r - threshold) / max(1.0 - threshold, 0.02);
    if (s <= 0.0) {
        return 0.0;
    }
    float tall = clamp(0.26 + 0.6 * s + 1.0 * (m.g - 0.45), 0.2, 1.0);
    float hp = h / tall;
    if (hp >= 1.0) {
        return 0.0;
    }
    // a flat base, a dome above it: the footprint shrinks going up
    float body = smoothstep(0.0, 0.42, s - 0.3 * hp * hp) * (1.0 - smoothstep(0.55, 1.0, hp)) * smoothstep(0.0, 0.04, h);
    if (body <= 0.0) {
        return 0.0;
    }
    // the billows bite harder higher up: the base stays flat and whole, the tops and sides are cauliflower
    float bite = mix(0.55, 1.0, smoothstep(0.02, 0.2, h));
    float d = body - (1.0 - smoothstep(0.2, 0.85, broad.x)) * 0.95 * bite;
    if (d <= -0.25) {
        return 0.0;
    }
    g_near = true;
    // the lumps both eat and add (round 0 on average), so that the edges bulge
    float lump = 1.0 - smoothstep(0.5 * LUMP_FAR, LUMP_FAR, g_dist);
    if (lump > 0.0) {
        d += lump * (noise3(q / LUMP_PERIOD).x - 0.52) * 0.95 * bite;
    }
    if (d <= 0.0) {
        return 0.0;
    }
    float detail = 1.0 - smoothstep(0.5 * DETAIL_FAR, DETAIL_FAR, g_dist);
    if (detail > 0.0) {
        float fine = noise3(q / DETAIL_PERIOD).y;
        d -= detail * (1.0 - fine) * 0.32 * (1.0 - smoothstep(0.1, 0.55, d));
    }
    // softer far away, where an edge is thinner than a step
    return clamp(d * mix(2.6, 1.3, smoothstep(900.0, 4500.0, g_dist)), 0.0, 1.0);
}

// ---- the march --------------------------------------------------------------------------------------------------------------
const float EXTINCTION = 0.14;      // per unit at density 1
const float T_MAX = 9000.0;         // 27 km: the clouds fade out before it
#ifdef LOW
const float STEP_BASE = 8.0;        // the half-size rays are twice as far apart, and their steps longer: about a quarter fewer
const float STEP_GROW = 0.030;
#else
const float STEP_BASE = 6.0;
const float STEP_GROW = 0.022;
#endif
const float REFINE = 0.5;           // inside and at the edge of a cloud the steps are this much shorter
const int MAX_STEPS = 190;
const int BISECT = 3;
const int LIGHT_STEPS = 4;
const float OPAQUE = 0.03;          // the march stops when this little still comes through

float haze(float t, float a, float b) {
    return clamp((t - a) / max(b - a, 1.0), 0.0, 1.0);
}

float henyey(float mu, float g) {
    return (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * mu, 1.5);
}

// The optical depth from p (a world position) towards the sun, in a few growing steps.
float light_depth(vec3 p, vec3 light, float time) {
    float sum = 0.0;
    float s = 0.0;
    float len = 9.0;
    float dist = g_dist;
    for (int i = 0; i < LIGHT_STEPS; i++) {
        vec3 q = p + light * (s + 0.5 * len);
        if (q.y >= c.v[8].y) {
            break;
        }
        g_dist = max(dist, i < 2 ? DETAIL_FAR : LUMP_FAR); // the shadows need less detail than the outlines
        sum += cloud_density(q, time) * len;
        s += len;
        len *= 2.0;
    }
    g_dist = dist;
    return sum * EXTINCTION;
}

// The next of the short steps' fixed places after t: every ray has them where steps of REFINE * (STEP_BASE + STEP_GROW * t) from the
// eye would fall, whatever its jitter, so that neighbouring pixels look for a cloud's surface in the same places.
float next_place(float t) {
    float k = floor(log(1.0 + t * (STEP_GROW / STEP_BASE)) / (STEP_GROW * REFINE) + 0.01) + 1.0;
    return (exp(k * STEP_GROW * REFINE) - 1.0) * (STEP_BASE / STEP_GROW);
}

// The stretch of the ray, from the eye on, that lies between the base and the top and short of T_MAX (empty unless x < y).
vec2 slab(vec3 eye, vec3 ray) {
    float base = c.v[8].x;
    float top = c.v[8].y;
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
vec4 march(vec3 eye, vec3 ray, float t_near, float t_far, float jitter, out vec4 near_sum) {
    float base = c.v[8].x;
    float top = c.v[8].y;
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
        float phase = 0.55 * henyey(mu, 0.55) + 0.45 * henyey(mu, -0.2);
        phase = 0.72 + 0.28 * min(phase, 5.0);
#ifdef LOOK
        vec3 sun = lk_sun(light) * 0.66;
        vec3 up = lk_ambient(vec3(0.0, 1.0, 0.0));
        vec3 side = lk_ambient(vec3(1.0, 0.0, 0.0));
        vec3 veil = lk_sky(normalize(vec3(ray.x, 0.0, ray.z)), light);
        vec3 under = mix(side, veil, 0.3) * 0.62; // the light from around at the base and at the top
        vec3 over = mix(side, up, 0.6) * 0.80;
#endif
        // Coarse steps through empty air (their places jittered). The first sample near a cloud (in its smooth shape, which is much
        // thicker than a step) goes back one step and looks on in short ones at fixed places; the first of those inside the cloud is
        // followed back to the surface by halving, and the short steps inside start there. So the edge is where it is and not where a
        // long step happened to fall, and there is no grain (there is no history to average over).
        float t = t_in;
        float done = t_in; // what the short steps have summed up to
        float air = t_in;  // the last place found outside
        bool fine = false;
        bool inside = false;
        int empty = 0;
        float tau = 0.0;
        int lit_age = 0; // the way to the sun is found at every other sample in cloud
        for (int i = 0; i < MAX_STEPS; i++) {
            if (t >= t_end) {
                break;
            }
            float dt = STEP_BASE + STEP_GROW * t;
            float next = !fine ? t + dt : inside ? t + dt * REFINE : next_place(t);
            float seg = min(next, t_end) - t;
            float at = t + seg * (fine ? 0.5 : jitter);
            vec3 p = eye + ray * at;
            g_dist = at;
            float d = cloud_density(p, time) * (1.0 - smoothstep(0.7 * T_MAX, T_MAX, at));
            if (g_clear) {
                // nothing for some way round: step over it
                seg = max(dt, CLEAR_REACH / horiz);
                fine = false;
                inside = false;
            } else if (d > 0.0 || g_near) {
                if (!fine) {
                    fine = true;
                    empty = 0;
                    inside = false;
                    t = max(at - dt, done);
                    air = t;
                    continue;
                }
                empty = 0;
                if (d > 0.0 && !inside) {
                    float out_of = air;
                    float in_it = at;
                    for (int k = 0; k < BISECT; k++) {
                        float mid = 0.5 * (out_of + in_it);
                        g_dist = mid;
                        if (cloud_density(eye + ray * mid, time) > 0.0) {
                            in_it = mid;
                        } else {
                            out_of = mid;
                        }
                    }
                    inside = true;
                    lit_age = 0;
                    // never back before the last step's end: it costs about a millisecond more a frame (measured from above), and
                    // without it the faint lines that this leaves on undersides seen at a grazing angle go
                    t = max(out_of, done);
                    continue;
                }
                done = t + seg;
                if (d <= 0.0) {
                    inside = false;
                    air = at;
                    if (!passed && done >= t_near) {
                        near_sum = vec4(col, through);
                        passed = true;
                    }
                    t = done;
                    continue;
                }
                if (lit_age == 0) {
                    tau = light_depth(p, light, time);
                }
                lit_age = 1 - lit_age;
                // direct light, with a slower second term for the light scattered many times inside the cloud
                float e = max(max(exp(-tau), 0.55 * exp(-0.18 * tau)), 0.12);
                float h = clamp((p.y - base) / (top - base), 0.0, 1.0);
#ifdef LOOK
                vec3 ambient = mix(under, over, smoothstep(0.0, 0.55, h));
#else
                vec3 ambient = mix(c.v[11].rgb, c.v[12].rgb, smoothstep(0.0, 0.55, h));
#endif
                // thin stuff glows, thick is grey: what gives the flat base its form
                ambient *= 1.1 - 0.2 * d;
#ifdef LOOK
#ifdef LK_TIME
                float far_off = lk_haze_share(at, c.v[6].w, c.v[7].w);
                if (day.haze.x > 0.0) {
                    far_off += (1.0 - far_off) * wx_haze(ray, at);
                }
                vec3 lit = mix(ambient + sun * (e * phase), veil, far_off);
#else
                vec3 lit = mix(ambient + sun * (e * phase), veil, lk_haze_share(at, c.v[6].w, c.v[7].w));
#endif
#else
                vec3 lit = ambient + c.v[10].rgb * (e * phase * 0.46);
                lit = mix(lit, c.v[6].rgb, 0.92 * haze(at, c.v[6].w, c.v[7].w));
#endif
                float keep = exp(-d * EXTINCTION * seg);
                if (!passed && t + seg >= t_near) {
                    float part = exp(-d * EXTINCTION * max(t_near - t, 0.0));
                    near_sum = vec4(col + lit * (through * (1.0 - part)), through * part);
                    passed = true;
                }
                col += lit * (through * (1.0 - keep));
                through *= keep;
                if (through < OPAQUE) {
                    break;
                }
            } else if (fine) {
                done = t + seg;
                inside = false;
                air = at;
                empty++;
                if (empty > 4) {
                    fine = false;
                }
            }
            if (!passed && t + seg >= t_near) {
                near_sum = vec4(col, through);
                passed = true;
            }
            t += seg;
        }
    }
#ifdef LOOK
    // the light so far belongs to the share 1 - through: encoded as a colour of its own and weighed again below
    vec3 shown = lk_finish(col / max(1.0 - through, 1.0e-3));
    vec3 near_shown = lk_finish(near_sum.rgb / max(1.0 - near_sum.a, 1.0e-3));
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
    return c.v[8].z * (1.0 - exp(-sum * (span / 3.0) * EXTINCTION * 0.6));
}

// ---- the compositing --------------------------------------------------------------------------------------------------------
// The pixel's output from the marched sums (rgb light, a transmittance) of its near and far surfaces and the ground's shade, which
// lies behind the clouds. To be blended colour = out.rgb + behind * (1 - out.a).
vec4 composite(vec4 far_sum, vec4 near_sum, float near_share, float shade) {
    vec4 sum = mix(far_sum, near_sum, near_share);
    return vec4(min(sum.rgb, vec3(1.0)), 1.0 - sum.a * (1.0 - shade));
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
        sum += cloud_density(vec3(q.x + lean.x * up, base + up, q.y + lean.y * up), c.v[8].w);
        above += cloud_density(vec3(q.x, base + up, q.y), c.v[8].w);
    }
    float k = (span / 3.0) * EXTINCTION * 0.6;
    out_color = vec4(1.0 - exp(-sum * k), 1.0 - exp(-above * k), 0.0, 1.0);
}
#elif defined(LOW)
// A pixel of the half-size target stands for the four of the frame round its centre; its ray runs through the whole band.
void main() {
    vec3 ray = ray_at(gl_FragCoord.xy * 4.0 / c.v[13].xy - 1.0);
    vec3 origin = vec3(c.v[4].x, 0.0, c.v[4].y);
    vec4 near_sum;
    out_color = march(c.v[3].xyz + origin, ray, 1.0e9, 1.0e9, jitter_here(), near_sum);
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
    vec2 band = slab(eye + origin, ray);
    // is there a surface within the cloud band of this ray?
    bool within = (t_far > band.x && t_far < band.y) || (edge && t_near > band.x && t_near < band.y);
    if (c.v[5].w > 0.5 && !within) {
        // each sum is the whole band (from the half-size march) or nothing
        vec4 low = textureLod(u_low, gl_FragCoord.xy / (2.0 * c.v[13].zw), 0.0);
        bool some = band.x < band.y;
        far_sum = some && t_far >= band.y ? low : vec4(0.0, 0.0, 0.0, 1.0);
        near_sum = !edge ? far_sum : some && t_near >= band.y ? low : vec4(0.0, 0.0, 0.0, 1.0);
    } else {
        far_sum = march(eye + origin, ray, edge ? t_near : 1.0e9, t_far, jitter_here(), near_sum);
    }

    float shade = 0.0;
#ifndef LOOK
    if (solid > 0.0 && t_near < T_MAX) {
        shade = ground_shade(eye + origin + ray * t_near) * solid * (1.0 - haze(t_near, c.v[9].x, c.v[9].y));
    }
#endif
    out_color = composite(far_sum, near_sum, near_share, shade);
}
#endif
