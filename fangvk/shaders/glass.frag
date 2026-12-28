#version 450
#extension GL_GOOGLE_include_directive : require
// Dedicated premultiplied see-through glass pass (P_GLASS) for open-house window panes/splinters (MAT_GLASS + SPLINTERS)
// and vehicle/boat windows (MAT_CARGLASS). Drawn after opaque scenery, water, and volumetric clouds with depth test only
// (no depth write), using ONE / ONE_MINUS_SRC_ALPHA for colour and ZERO / ONE for alpha so destination glow/AO alpha is untouched.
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

layout(location = 0) out vec4 out_color;

#define LK_SET 0
#include "look.glsl"
#ifdef LK_TIME
const int GLASS = 8;
const int LAMPGLASS = 29;
#include "night_scene.glsl"
#include "roomlight.glsl"
#endif
#include "look_shadow.glsl"
#include "glass.glsl"

void main() {
    int packed_mat = int(v_mat + 0.5);
    int mat = packed_mat & 31;
    float kept = 0.5 * float(packed_mat >> 15);
    bool is_car = (mat == 24);

    vec3 gn = normalize(v_normal);
    vec3 l = pc.light_ambient.xyz;
    vec3 pos = v_rel + pc.cam_fog_end.xyz;
    vec3 w = pos + vec3(lk.origin.x, 0.0, lk.origin.y);
    vec3 view = normalize(v_rel);
    float pixel = max(length(dFdx(v_rel)), length(dFdy(v_rel)));

    // Detect room-facing side of an open-house window so we reflect the room interior instead of the outdoor sky.
    vec3 room_lit = lk_room(gn);
    float in_room = 0.0;
#ifdef LK_TIME
    if (!is_car) {
        vec3 rl;
        float hit = rl_light(pos + gn * 0.05, gn, 0.25, rl);
        if (hit > 0.0) {
            room_lit = rl;
            in_room = hit;
        }
    }
#endif
    float inside_face = (!is_car && in_room > 0.0) ? clamp(in_room, 0.0, 1.0) : 0.0;

    vec3 tu;
    vec3 tv;
    gls_tangent(gn, tu, tv);
    vec2 uv = gls_pane_uv(w, gn, tu, tv);
    float grime = is_car ? (0.15 + 0.25 * gls_grime(uv, pixel, 0.6)) : gls_grime(uv, pixel, kept);

    float wet = 0.0;
    float rain = 0.0;
#ifdef LK_TIME
    wet = day.air.x * (1.0 - inside_face);
    rain = day.air.z * (1.0 - inside_face);
#endif
    vec3 n = gls_perturb_normal(gn, gn, tu, tv, uv, pixel, is_car ? 0.008 : 0.024, wet, rain, lk.origin.z);
    float nv = max(dot(-view, n), 0.0);

    vec3 tint_col;
    float F;
    float alpha;
    if (is_car) {
        tint_col = lk_linear(v_color) * vec3(0.22, 0.28, 0.26);
        F = 0.095 + 0.805 * pow(1.0 - nv, 4.5);
        float tint_cov = mix(0.32, 0.42, grime);
        alpha = clamp(1.0 - (1.0 - F) * (1.0 - tint_cov), 0.38, 0.94);
    } else {
        tint_col = mix(vec3(0.16, 0.19, 0.17), vec3(0.24, 0.24, 0.21), grime);
        F = (0.070 + 0.830 * pow(1.0 - nv, 4.5)) * mix(1.0, 0.42, inside_face);
        float dust_cov = mix(0.06, 0.24, grime) + 0.04 * (1.0 - clamp(kept, 0.0, 1.0));
        alpha = clamp(1.0 - (1.0 - F) * (1.0 - dust_cov), 0.11, 0.90);
    }

    float cshade = lk_cloud_shade(w, l);
    float sun = sun_shadow(pos, gn, clamp(dot(gn, l), 0.0, 1.0), 1.0) * cshade;
#ifdef LK_TIME
    sun = nt_sun(sun, cshade, inside_face > 0.5);
#endif
    vec3 around = mix(lk_ambient(n), room_lit, inside_face);
    vec3 dust_lit = tint_col * (lk_sun(l) * (max(dot(n, l), 0.0) * sun) + around);
#ifdef LK_TIME
    if (inside_face > 0.5) {
        if (day.car.w > 0.0 && day.car_dir.w <= 0.0) {
            dust_lit += tint_col * nt_torch(pos, n);
        }
        if (day.amb_below.w > 0.5) {
            dust_lit += tint_col * nt_fires(pos, n);
        }
    } else {
        if (day.amb_below.w > 0.5) {
            dust_lit += tint_col * nt_lamps(pos, n) * 0.5;
        }
        dust_lit += tint_col * nt_headlamps(pos, n) * 0.5;
    }
#endif

    vec3 env_out = gls_env_outdoor(view, n, l, w, grime);
    vec3 env_in = gls_env_indoor(view, n, room_lit);
    vec3 env = mix(env_out, env_in, inside_face);

    float ref_share = clamp(F / max(alpha, 1.0e-4), 0.0, 1.0);
    vec3 surf_lin = mix(dust_lit, env, ref_share);

    vec3 glint_lin = vec3(0.0);
    if (sun > 0.0 && inside_face < 0.5) {
        vec3 h = normalize(l - view);
        float gloss = is_car ? 260.0 : mix(240.0, 95.0, grime);
        float spec = is_car ? 1.65 : mix(1.75, 0.65, grime);
        glint_lin += lk_sun(l) * (spec * sun * pow(max(dot(n, h), 0.0), gloss));
    }
#ifdef LK_TIME
    if (inside_face < 0.5) {
        float lamp_gloss = is_car ? 150.0 : mix(130.0, 60.0, grime);
        glint_lin += gls_lamp_glints(pos, n, view, lamp_gloss, wet);
    }
#endif

    vec3 no_glint = lk_finish(lk_haze(surf_lin, v_rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w));
    vec3 with_glint = lk_finish(lk_haze(surf_lin + glint_lin, v_rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w));
    vec3 glint_add = max(with_glint - no_glint, vec3(0.0));
    out_color = vec4(no_glint * alpha + glint_add, alpha);
}
