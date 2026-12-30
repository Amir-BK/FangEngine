#version 450
#extension GL_GOOGLE_include_directive : require
// The see-through water near the eye (the richer look with a sea), drawn after everything opaque, twice over the same triangles: with
// THROUGH what is behind it is multiplied by what the surface lets through, and the nearest surface goes into the depth; then what that
// one gives itself is added (the sky it mirrors, the sun's glitter, foam). One pass with dual-source blending was tried: no faster.
// What lies under the sea has been coloured by the way through the water already (look.frag), so for the sea the first pass only takes
// off what is mirrored away and darkens wet sand; lakes and rivers above the sea's level take their colour from the depth at the
// water's own corners. Far off the surface goes over into far.frag's water, which lets nothing through.
// The shore (lace, thin sheet, wet sand) takes ideas from LonelyIsland's foam.wgsl and water.wgsl, commit 68df25d, MIT licence,
// (c) 2026 Zicore (THIRD-PARTY-NOTICES.md); modified: none of its code is run as it was, it drives all from a distance to the shore.
layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start;
    vec4 cam_fog_end;
    vec4 light_ambient;
    vec4 phases;
} pc;

#ifndef THROUGH
layout(set = 0, binding = 0) uniform sampler2DShadow u_shadow;
#endif

layout(location = 0) in vec3 v_rel;
layout(location = 1) in vec4 v_data;  // depth (game units), shore distance, swell share, 1 above the sea's level
layout(location = 2) in vec2 v_slope; // of the swell
layout(location = 3) in vec3 v_flow;  // which way the water runs (renderer units a second), and how white it is

layout(location = 0) out vec4 out_color;

#define LK_SET 0
#include "look.glsl"
#ifndef THROUGH
#include "look_shadow.glsl"
#endif
#include "surf.glsl"

// Lace: 0 on the walls of a net of cells, up to about 1 in the middle of a cell; `freq` cells to a unit (a power of two).
float lace(vec2 p, float freq) {
    vec2 q = p * freq;
    vec2 i = floor(q);
    vec2 f = q - i;
    ivec2 m = ivec2(int(4096.0 * freq) - 1);
    float a = 8.0;
    float b = 8.0;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            ivec2 c = (ivec2(i) + ivec2(x, y)) & m;
            vec2 d = vec2(float(x), float(y)) + vec2(sf_hash(c), sf_hash(c + ivec2(19, 7))) * 0.9 - f;
            float r = dot(d, d);
            if (r < a) {
                b = a;
                a = r;
            } else if (r < b) {
                b = r;
            }
        }
    }
    return sqrt(b) - sqrt(a);
}

// How much of the surface is white with foam of thickness `thick` (0 none, 1 closed): thin foam is only the walls between the holes,
// and it opens as it ages. Far off it is its mean.
float foam_cover(vec2 p, float t, float thick, float pixel) {
    if (thick <= 0.02) {
        return 0.0;
    }
    float far = smoothstep(0.03, 0.12, pixel);
    float white = thick * 0.6;
    if (far < 1.0) {
        vec2 warp = vec2(lk_noise(p + 61.0, 2.0), lk_noise(p + 87.0, 2.0)) - 0.5;
        float big = lace(p + 0.30 * warp + vec2(0.0625, 0.0) * t, 4.0);
        float fine = lace(p - 0.20 * warp + vec2(0.0, 0.0625) * t, 16.0);
        float wall = mix(big, fine, 0.35);
        float bubbles = (lk_noise(p - vec2(0.0625, 0.0625) * t, 16.0) - 0.5) * clamp(1.6 - 3.2 * pixel * 16.0, 0.0, 1.0);
        wall += 0.08 * bubbles;
        float near = smoothstep(-0.06, 0.06, thick * thick * 0.95 + thick * 0.12 - wall - 0.03);
        white = mix(near * min(0.55 + thick, 1.0), white, far);
    }
    return white;
}

// Water that runs (docs/design/flow.md). A pattern carried along by a flow that differs from place to place would be drawn out without end, so
// there are two of them, each carried for RUN_T seconds round its own place and then begun again, and each is out of sight when it does.
const float RUN_T = 1.6;

// Streaks along the flow: noise that is smeared the way the water goes.
float run_streaks(vec2 q, vec2 way, float pixel) {
    float sum = 0.0;
    for (int i = -2; i <= 2; i++) {
        sum += lk_noise(q + way * (0.24 * float(i)), 4.0);
    }
    return mix(0.5, 0.5 + (sum * 0.2 - 0.5) * 1.9, clamp(1.6 - 9.0 * pixel, 0.0, 1.0));
}

// The sheet of a fall: accelerating dual-speed vertical ridged whitewater chutes with stretched foam texture and lateral rib gradient.
// Uses sign-matched dominant-axis projection scaled by max(|way.x|, |way.y|) so huge world coords never amplify per-triangle jitter while keeping 45° spacing uniform.
// Returns vec2(foam_amount, rib_slope).
vec2 fall_threads(vec2 p, vec2 way, float h, float t, float white, float pixel) {
    float dom = max(max(abs(way.x), abs(way.y)), 0.7071);
    float u = (abs(way.x) > abs(way.y) ? (p.y * (way.x >= 0.0 ? 1.0 : -1.0)) : (-p.x * (way.y >= 0.0 ? 1.0 : -1.0))) / dom;
    float st = mod(t, 1024.0);
    float accel = 1.0 + 0.55 * clamp(white, 0.0, 1.0);
    float d1 = h * 0.85 + st * 2.9 * accel;
    float d2 = h * 1.55 + st * 4.5 * accel;
    float uw = u + 0.16 * (lk_noise(vec2(u * 1.6, d1 * 0.42), 1.0) - 0.5);
    float jets = lk_noise(vec2(uw * 2.2 + 0.37, d1 * 0.22), 1.0);
    float n1 = lk_noise(vec2(uw * 5.6, d1 * 0.65 + 7.0), 1.0);
    float n1l = lk_noise(vec2(uw * 5.6 - 0.10, d1 * 0.65 + 7.0), 1.0);
    float n1r = lk_noise(vec2(uw * 5.6 + 0.10, d1 * 0.65 + 7.0), 1.0);
    float n2 = lk_noise(vec2(uw * 13.0 + 3.1, d2 * 1.05 + 19.0), 1.0);
    float r1 = 1.0 - abs(2.0 * n1 - 1.0);
    float r2 = 1.0 - abs(2.0 * n2 - 1.0);
    r1 = r1 * r1;
    r2 = r2 * r2;
    float fine_keep = clamp(1.8 - 22.0 * pixel, 0.0, 1.0);
    float spray = mix(0.5, lk_noise(vec2(uw * 10.5, d2 * 2.2 + 5.0), 2.0), fine_keep);
    float lip_foam = exp(-pow((white - 0.24) / 0.14, 2.0)) * (0.48 + 0.52 * r1);
    float plunge = smoothstep(0.66, 0.94, white);
    float churn_ring = exp(-pow((white - 0.86) / 0.09, 2.0)) * (0.4 + 0.6 * r2);
    float body = 0.34 * jets + 0.32 * r1 + 0.22 * r2 + 0.12 * spray;
    float foam_out = max(max(smoothstep(0.18, 0.76, body + 0.42 * (white - 0.28)), lip_foam * 0.96), max(plunge, churn_ring * 0.92));
    float rib = (n1r - n1l) * 3.4;
    return vec2(clamp(foam_out, 0.0, 1.0), rib);
}

// The wake at `at` (renderer units): x the foam's thickness, yz the slope of the waves that spread from it.
vec3 wake_at(vec2 at) {
    vec3 sum = vec3(0.0);
    if (lk.wake_about.z <= 0.0 || distance(at, lk.wake_about.xy) > lk.wake_about.z) {
        return sum;
    }
    float beam = lk.wake_about.w;
    for (int i = 0; i < 25; i++) {
        vec4 a = lk.wake[i];
        vec4 b = lk.wake[i + 1];
        if (b.w < 0.0) {
            break;
        }
        vec2 ab = b.xy - a.xy;
        float u = dot(at - a.xy, ab) / max(dot(ab, ab), 1.0e-6);
        float k = clamp(u, 0.0, 1.0);
        vec2 d = at - (a.xy + ab * k);
        float off = length(d);
        float age = mix(a.z, b.z, k);
        float power = mix(a.w, b.w, k) * (1.0 - age);
        // the churned water astern, and the two arms that run apart
        float c = off / (beam * (0.55 + 1.3 * age));
        sum.x = max(sum.x, 0.95 * power * (1.0 - age) * exp(-c * c));
        float beside = smoothstep(-0.25, 0.0, u) * (1.0 - smoothstep(1.0, 1.25, u));
        float width = beam * (0.16 + 0.7 * age);
        float q = (off - beam * (0.95 + 6.0 * age)) / width;
        float arm = exp(-q * q) * beside * power;
        sum.x = max(sum.x, 0.75 * arm * (1.0 - age));
        vec2 slope = d / max(off, 1.0e-3) * (-0.55 * q * arm);
        if (dot(slope, slope) > dot(sum.yz, sum.yz)) {
            sum.yz = slope;
        }
    }
    return sum;
}

// How far up the sand a wave's sheet is (0 to 1) at `tau` of its period, and when in it the sheet has left a place that lies `x` of
// the whole way up.
float run_up(float tau) {
    if (tau < 0.3) {
        float a = 1.0 - tau / 0.3;
        return 1.0 - a * a;
    }
    float b = (tau - 0.3) / 0.7;
    return 1.0 - b * sqrt(b);
}

float left_at(float x) {
    float a = max(1.0 - x, 0.0);
    return 0.3 + 0.7 * pow(a, 0.6667);
}

void main() {
    vec3 l = pc.light_ambient.xyz;
    vec3 pos = v_rel + pc.cam_fog_end.xyz;
    vec3 w = pos + vec3(lk.origin.x, 0.0, lk.origin.y);
    vec2 p = w.xz;
    float t = lk.origin.z;
    float dist = length(v_rel);
    vec3 view = v_rel / max(dist, 1.0e-4);
    vec2 ax = dFdx(pos.xz);
    vec2 ay = dFdy(pos.xz);
    float pixel = max(length(dFdx(v_rel)), length(dFdy(v_rel)));
    float depth = v_data.x;
    float shore = v_data.y;
    bool sea = v_data.z > 0.5;
    bool fresh = v_data.w > 0.5;
    float wind = max(lk.origin.w - 1.0, 0.0);
    // which way the shore lies (the gradient of the distance to it)
    vec2 ds = vec2(dFdx(shore), dFdy(shore));
    float det = ax.x * ay.y - ax.y * ay.x;
    vec2 off = abs(det) > 1.0e-12 ? vec2(ds.x * ay.y - ds.y * ax.y, ds.y * ax.x - ds.x * ay.x) / det : vec2(0.0);
    off /= max(length(off), 1.0e-3);

    float run = length(v_flow.xy);
    bool runs = run > 0.004;
    float falling = 0.0; // 1 on the sheet of a fall
    vec3 face_n = vec3(0.0, 1.0, 0.0);
    if (runs) {
        vec3 raw_n = cross(dFdx(v_rel), dFdy(v_rel));
        float rl = length(raw_n);
        if (rl > 1.0e-9) {
            face_n = raw_n / rl;
            if (dot(face_n, view) > 0.0) {
                face_n = -face_n;
            }
        }
        falling = 1.0 - smoothstep(0.56, 0.84, abs(face_n.y));
    }
    float near = 1.0 - smoothstep(40.0, 200.0, dist);
    float farness = max(smoothstep(50.0, 170.0, dist), 1.0 - smoothstep(0.02, 0.09, -view.y)); // (nothing is seen through it at a glance)
    farness = mix(farness, smoothstep(50.0, 170.0, dist), falling);
    if (lk.join.y > 0.0) { // all of it where the chunks end, however short the view is: beyond is far.frag's water
        farness = max(farness, smoothstep(0.5 * lk.join.y, lk.join.y, length(v_rel.xz)));
    }
    float rough_a = mix(0.5, lk_noise(p, 1.0), clamp(1.6 - 3.2 * pixel, 0.0, 1.0));
    float rough_b = mix(0.5, lk_noise(p + 5.0, 8.0), clamp(1.6 - 25.6 * pixel, 0.0, 1.0));
    float s = shore + near * (26.0 * (rough_a - 0.5) + 9.0 * (rough_b - 0.5)); // the shore distance, made uneven

    // ---- the sheet that runs up the beach and drains ----
    float sheet = 1.0;
    float wet = 1.0 - farness; // (under the sheet it is wet)
    float there = 1.0;
    float thick = 0.0; // of the foam
    float surf_far = 1.0 - smoothstep(150.0, 320.0, dist);
    if (s < 260.0) { // (beyond, all of this is as set above)
        float period = sea ? SF_PERIOD : 4.0;
        float beat = t / period + 0.55 * sf_noise(p + 17.0, 0.0625) + 0.20 * sf_noise(p + 41.0, 0.25);
        float tau = fract(beat);
        int wave = int(floor(beat));
        float reach = sea ? 25.0 + 95.0 * sf_size(p, wave) : 9.0;
        float reach_before = sea ? 25.0 + 95.0 * sf_size(p, wave - 1) : 9.0;
        float x = -s; // inland of the still shore line
        float front = x + 4.0 - reach * run_up(tau); // below 0: the sheet covers this place
        sheet = 1.0 - smoothstep(-3.0 - 60.0 * pixel, 3.0 + 60.0 * pixel, front);
        float still_water = smoothstep(-0.2, 0.5 + min(20.0 * pixel, 2.0), depth - near * (1.6 * rough_a + 0.5 * rough_b));
        float inland = 1.0 - smoothstep(105.0, 150.0, x); // the sand ends somewhere: nothing of this beyond
        there = max(still_water, sheet) * inland;
        // wet sand: how long ago the sheet was here
        float age = 9.0;
        float from = max(x + 4.0, 0.0);
        if (from < reach && tau > left_at(from / reach)) {
            age = tau - left_at(from / reach);
        } else if (from < reach_before) {
            age = max(tau + 1.0 - left_at(from / reach_before), 0.0);
        }
        wet = max(exp(-1.5 * age), 0.85 * (1.0 - smoothstep(0.0, 35.0, x))) * (1.0 - smoothstep(110.0, 150.0, x));
        wet = max(wet, sheet * (1.0 - smoothstep(110.0, 150.0, x))) * (1.0 - farness); // (under the sheet it is wet)
        if (there <= 0.003 && wet <= 0.03) {
            discard;
        }
        // the sheet's own foam: a bright line at its front and lace behind, thinner as it drains
        if (surf_far > 0.0) {
            float drain = 1.0 - 0.75 * smoothstep(0.3, 1.0, tau);
            float big = sea ? clamp(reach / 90.0, 0.0, 1.0) : 0.25;
            float line = exp(-max(-front, 0.0) / (sea ? 9.0 : 3.0));
            thick = max(thick, sheet * big * drain * (0.90 * line + 0.45 * exp(-max(-front, 0.0) / 70.0)) * surf_far);
            // and what stays at the still line
            thick = max(thick, (sea ? 0.45 : 0.25) * exp(-abs(s - 10.0) / 22.0) * (0.4 + 0.6 * rough_a) * surf_far);
        }
    }

    // ---- the surf: swell that stands up, breaks and leaves foam ----
    float face = 0.0; // the shaded front of a swell
    float hump = 0.0; // its slope towards the open water
    if (sea && surf_far > 0.0) {
        if (s < 720.0) {
            float phase = sf_phase(p, s, t);
            float f = fract(phase);
            int k = int(floor(phase));
            float behind = sf_size(p, k);
            float ahead = sf_size(p, k + 1);
            float c = f < 0.5 ? f : f - 1.0; // from the nearest crest, above 0 on its seaward side
            float size = f < 0.5 ? behind : ahead;
            float breaking = 1.0 - smoothstep(150.0, 290.0, s);
            float ashore = smoothstep(-30.0, 25.0, s);
            float trail = exp(-6.0 * f) * behind;
            float lip = smoothstep(0.93, 0.995, f) * ahead;
            thick = max(thick, 1.15 * breaking * ashore * max(trail, lip) * surf_far);
            float swell = smoothstep(720.0, 420.0, s) * (1.0 - 0.6 * breaking) * ashore * size;
            float q = c / 0.085;
            float bump = exp(-q * q);
            hump = -0.34 * q * bump * swell;
            float g = (c + 0.075) / 0.06;
            face = exp(-g * g) * swell * surf_far;
            thick = max(thick, 0.55 * swell * exp(-c * c / 0.0005) * smoothstep(430.0, 230.0, s) * surf_far);
        }
        // white horses on the open sea in a wind
        if (wind > 0.45 && dist < 140.0 && shore > 550.0) {
            float n1 = lk_noise(p + vec2(-0.1875, -0.0625) * t, 0.5);
            float n2 = lk_noise(p + vec2(-0.25, 0.125) * t, 2.0);
            float cap = smoothstep(0.74, 0.86, 0.6 * n1 + 0.4 * n2) * smoothstep(0.45, 0.85, wind);
            thick = max(thick, 0.7 * cap * smoothstep(550.0, 800.0, shore) * (1.0 - smoothstep(60.0, 140.0, dist)));
        }
    }
    vec3 wake = (lk.wake_about.z > 0.0 && surf_far > 0.0) ? wake_at(pos.xz) : vec3(0.0);
    thick = max(thick, wake.x * surf_far);
    vec2 way = vec2(0.0);
    vec2 at_a = p;
    vec2 at_b = p;
    float share = 0.5; // of the second pattern
    float foam;
    float fall_rib = 0.0;
    float flow_gloss = 0.0;
    if (runs) {
        way = v_flow.xy / run;
        float beat = t / RUN_T + lk_noise(p + 31.0, 0.25); // (not everywhere at once)
        float a = fract(beat);
        float b = fract(beat + 0.5);
        at_a = p - v_flow.xy * ((a - 0.5) * RUN_T);
        at_b = p + vec2(5.0, 11.0) - v_flow.xy * ((b - 0.5) * RUN_T);
        share = abs(2.0 * a - 1.0);
        float streaks = mix(run_streaks(at_a, way, pixel), run_streaks(at_b, way, pixel), share);
        float white = clamp(v_flow.z, 0.0, 1.0) * smoothstep(-2.0, 10.0, depth);
        // glossy current filaments visible even on calm streams, plus broken white water in rapids & confluences
        flow_gloss = smoothstep(0.56, 0.88, streaks) * smoothstep(0.02, 0.22, run) * (1.0 - falling);
        float torn = white * (0.04 + 1.12 * streaks) + 0.24 * white * white * white * white;
        torn = max(torn, 0.48 * smoothstep(0.62, 0.84, streaks) * smoothstep(0.02, 0.22, run));
        torn = max(torn, 0.36 * smoothstep(0.02, 0.2, white) * streaks);
        thick = clamp(max(thick, torn), 0.0, 1.0);
        foam = mix(foam_cover(at_a, 0.0, thick, pixel), foam_cover(at_b, 0.0, thick, pixel), share) * there;
        vec2 fall_data = fall_threads(p, way, pos.y, t, v_flow.z, pixel);
        foam = mix(foam, fall_data.x, falling);
        fall_rib = fall_data.y * falling;
    } else {
        foam = (thick > 0.02 && there > 0.0) ? foam_cover(p, t, clamp(thick, 0.0, 1.0), pixel) * there : 0.0;
    }
    float turbid = fresh ? clamp(0.16 + 0.30 * smoothstep(0.05, 0.9, run) + 0.48 * clamp(v_flow.z, 0.0, 1.0) + 0.22 * (lk_noise(p + 19.0, 0.0625) - 0.35), 0.12, 0.95) : 0.0;
    // distant coastal surf ribbons stay readable from the air without Voronoi lace()
    if (sea && s > -20.0 && s < 420.0 && dist > 150.0) {
        float far_w = smoothstep(150.0, 320.0, dist) * (1.0 - smoothstep(850.0, 1150.0, dist));
        float phase_f = sf_phase(p, s, t);
        float ff = fract(phase_f);
        float fsize = sf_size(p, int(floor(phase_f)));
        float ribbon = smoothstep(0.90, 0.99, ff) * smoothstep(420.0, 90.0, s) * smoothstep(-10.0, 20.0, s) * fsize;
        float shore_line = exp(-abs(s - 8.0) / 28.0) * 0.55;
        foam = max(foam, max(ribbon * 0.72, shore_line) * far_w * there);
    }

    // ---- the surface ----
    float lost;
    vec3 ripple = lk_water_normal(at_a, runs ? 0.25 * t : t, pixel, lost);
    if (runs) {
        float lost_b;
        ripple = mix(ripple, lk_water_normal(at_b, 0.25 * t, pixel, lost_b), share);
    }
    vec2 slope = -ripple.xz / ripple.y * smoothstep(0.0, 18.0, depth + 3.0);
    if (runs) {
        // the faster it runs, the rougher — with clear flow-aligned ripples even on gentle streams
        float rough = (0.09 * smoothstep(0.02, 0.45, run) + 0.34 * v_flow.z) * clamp(1.6 - 6.0 * pixel, 0.0, 1.0) * (1.0 - falling);
        slope = slope * (1.0 + 1.45 * smoothstep(0.02, 0.45, run)) + rough * mix(lk_noised(at_a, 2.0).yz + 0.65 * lk_noised(at_a, 4.0).yz, lk_noised(at_b, 2.0).yz + 0.65 * lk_noised(at_b, 4.0).yz, share);
    }
    slope += v_slope * (1.0 - smoothstep(8.0, 70.0, dist)) + off * hump * surf_far + wake.yz * surf_far;
#ifdef LK_TIME
    if (day.air.z > 0.0) {
        slope += wx_rings(p, t, day.air.z, pixel);
    }
#endif
    vec3 n = normalize(vec3(-slope.x, 1.0, -slope.y));
    n = normalize(mix(n, vec3(0.0, 1.0, 0.0), farness));
    lost = mix(lost, 1.0, max(farness, smoothstep(12.0, 80.0, dist)));
    float mirrored = lk_water_fresnel(n, view, lost);
    // the shaded front of a swell mirrors less and looks deeper
    mirrored *= 1.0 - max(0.6 * face, 0.85 * falling);
    float down = max(-view.y, 0.0);
    float below = max(depth, 0.0);
    vec3 through = vec3(1.0 - mirrored) * (1.0 - farness);
    if (fresh) {
        through *= lk_fresh_through(below * (1.0 + 0.8 / max(down, 0.32)), turbid);
    }
    through *= mix(vec3(1.0), vec3(0.72, 0.83, 0.88), face);
    // wet sand is darker, under the sheet too
    vec3 wetted = mix(vec3(1.0), vec3(0.60, 0.60, 0.59), wet * (1.0 - smoothstep(2.0, 22.0, below)));
    if (fresh) {
        wetted *= 1.0 - 0.16 * exp(-max(shore, 0.0) / 14.0) * (1.0 - farness);
    }
    // far off over deep water nothing is seen through it, and the bed behind it may not be loaded yet: it is its own colour, not what is there
    float alone = fresh ? 0.0 : smoothstep(45.0, 75.0, dist) * smoothstep(500.0, 1200.0, below / max(down, 0.02));
    vec3 keep = through * (1.0 - foam) * (1.0 - alone);
    float wet_dry = 1.0 - smoothstep(0.0, 0.2, there);
#ifdef THROUGH
    out_color = vec4(mix(wetted, keep * wetted, there), 1.0);
#else
    vec3 sh_n = normalize(mix(vec3(0.0, 1.0, 0.0), face_n, falling));
    vec3 sh_pos = pos + face_n * (0.14 * falling);
    float sun = sun_shadow(sh_pos, sh_n, clamp(dot(sh_n, l), 0.0, 1.0), 1.0) * lk_cloud_shade(w, l);
    sun = mix(sun, 0.58 + 0.42 * sun, falling);
    vec3 up = vec3(0.0, 1.0, 0.0);
    vec3 falls = lk_sun(l) * (max(l.y, 0.0) * sun) + lk_ambient(up);
    vec3 fall_light = falls;
    if (falling > 0.0) {
        // Blend away raw per-triangle dFdx/dFdy facets toward a smooth curved downstream normal.
        vec3 smooth_n = vec3(way.x, 0.28 + 0.45 * (1.0 - smoothstep(0.0, 0.45, v_flow.z)), way.y);
        float snl = length(smooth_n);
        smooth_n = snl > 1.0e-5 ? smooth_n / snl : face_n;
        if (dot(smooth_n, view) > 0.0) {
            smooth_n = -smooth_n;
        }
        vec3 curve_n = normalize(mix(face_n, smooth_n, 0.90));
        vec3 lat = normalize(vec3(-way.y, 0.0, way.x));
        vec3 n_fall = normalize(curve_n + lat * (fall_rib * 0.55) + vec3(0.0, 0.24, 0.0));
        float f_ndl = clamp((dot(n_fall, l) + 0.55) / 1.55, 0.0, 1.0);
        fall_light = lk_sun(l) * (f_ndl * sun) + lk_ambient(n_fall) * 1.15;
        falls = mix(falls, fall_light, falling);
    }
    vec3 r = reflect(view, n);
    r.y = abs(r.y);
    vec3 sky = lk_water_sky(r, l, w);
    vec3 glint = sun > 0.0 ? lk_water_glint(n, view, l, sun, lost) : vec3(0.0);
    vec3 bed = (fresh ? lk_river_bed(p, pixel) : lk_water_bed(p, pixel) * lk_sea_bed_tint(p)) * falls;
    if (fresh && below < 280.0) {
        bed += lk_sun(l) * (max(l.y, 0.0) * sun) * vec3(0.42, 0.52, 0.36) * (0.35 * lk_caustics(p - l.xz * (below * 0.01 / max(l.y, 0.25)), t, below, pixel));
    }
    vec3 seen = fresh ? bed : lk_water_under(bed, below, down, falls); // what is behind, about
    vec3 own = vec3(0.0);
    if (fresh) {
        vec3 tint = lk_fresh_albedo(smoothstep(8.0, 180.0, below), turbid);
        own = tint * falls * (1.0 - lk_fresh_through(below * (1.0 + 0.8 / max(down, 0.32)), turbid)) * (1.0 - farness);
    }
    vec3 deep_col = lk_water_far(0.01 * shore, true, l);
    if (fresh) {
        deep_col = mix(deep_col, lk_fresh_albedo(0.85, turbid), 0.72 * (1.0 - smoothstep(0.5, 1.0, farness)));
    } else {
        // organic kelp/sandbar mottling on shallow coastal water so it never reads as uniform pristine blue
        float coast_mod = smoothstep(750.0, 120.0, shore);
        float patch_m = lk_noise(p + 27.0, 0.03125);
        deep_col *= mix(vec3(1.0), mix(vec3(0.76, 0.88, 0.82), vec3(1.08, 1.06, 0.94), patch_m), 0.42 * coast_mod);
    }
    float crest_mod = 1.0;
    if (falling < 0.5 && lost < 0.99) {
        crest_mod = exp(0.14 * lk_wave_crest(p, runs ? 0.25 * t : t) * (1.0 - lost));
    }
    vec3 deep = deep_col * crest_mod * falls * farness; // as far.frag has it
    vec3 lit = through * seen * wetted + (1.0 - mirrored) * (own * crest_mod + deep) + mirrored * sky + glint;
    if (runs) {
        // natural milky pale seafoam-jade aerated water (never neon cyan)
        vec3 aero = mix(vec3(0.38, 0.48, 0.46), vec3(0.48, 0.56, 0.56), falling);
        lit = mix(lit, aero * falls, mix(0.38 * clamp(v_flow.z, 0.0, 1.0), 0.74, falling) * (1.0 - foam));
        lit += falls * (0.045 * flow_gloss * (1.0 - foam));
        if (falling > 0.0) {
            // backlit subsurface glow on sun-facing falling curtains
            float sss = pow(max(dot(view, l), 0.0), 2.2);
            lit += lk_sun(l) * ((0.40 + 0.60 * sun) * 0.46 * falling * sss) * vec3(0.82, 0.92, 0.90);
        }
    }
    vec3 white = mix(vec3(0.82, 0.85, 0.83), vec3(0.92, 0.95, 0.96), falling) * falls;
    lit = mix(lit, white, foam);
    float fs = pc.offset_fog_start.w;
    float fe = pc.cam_fog_end.w;
    vec3 want = lk_haze(lit, v_rel, l, fs, fe);
    vec3 had = lk_haze(seen, v_rel, l, fs, fe);
    vec3 add = max(want - had * keep * wetted, vec3(0.0));
    // a shine of the sky on sand that is just wet
    float c = max(dot(-view, up), 0.0);
    vec3 sheen = lk_sky(vec3(view.x, abs(view.y), view.z), l) * (wet * wet * (0.05 + 0.35 * pow(1.0 - c, 4.0))) * wet_dry;
    add = add * there + sheen * (1.0 - there);
    out_color = vec4(add, there * 0.85); // attenuates bed ambient_share cleanly in linear HDR
#endif
}
